//! Optional single-writer, private storage. No file names from the network reach the filesystem.
use axum::{
    Json, Router,
    body::{Body, BodyDataStream, Bytes},
    extract::{DefaultBodyLimit, FromRequest, Multipart, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode as Status, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::{Stream, StreamExt, stream};
use serde::Serialize;
use std::{
    env, io,
    path::PathBuf,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, UNIX_EPOCH},
};
use tokio::{
    fs::{self, File},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufWriter},
    sync::{OnceCell, OwnedSemaphorePermit, Semaphore, mpsc},
    time::timeout,
};
use tower_http::timeout::TimeoutLayer;

#[derive(Clone, Copy)]
pub struct Limits {
    pub file_bytes: u64,
    pub body_bytes: u64,
    pub disk_bytes: u64,
    pub stored_files: usize,
    pub batch: usize,
    pub concurrent: usize,
    pub idle: Duration,
    pub total: Duration,
    pub buffer: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 3 << 30,
            body_bytes: 4 << 30,
            disk_bytes: 8 << 30,
            stored_files: 256,
            batch: 8,
            concurrent: 4,
            idle: Duration::from_secs(30),
            total: Duration::from_secs(3600),
            buffer: 64 * 1024,
        }
    }
}

#[derive(Default)]
struct Usage {
    count: usize,
    bytes: u64,
}

pub struct Store {
    root: PathBuf,
    secret: HeaderValue,
    limits: Limits,
    permits: Arc<Semaphore>,
    usage: OnceCell<Arc<Mutex<Usage>>>,
}

fn disk_error(error: io::Error) -> Status {
    match error.kind() {
        io::ErrorKind::NotFound => Status::NOT_FOUND,
        io::ErrorKind::StorageFull => Status::INSUFFICIENT_STORAGE,
        _ => Status::INTERNAL_SERVER_ERROR,
    }
}

impl Store {
    pub fn from_env() -> Result<Option<Arc<Self>>, &'static str> {
        match (env::var_os("FILE_ROOT"), env::var_os("FILE_TOKEN")) {
            (None, None) => Ok(None),
            (Some(root), Some(token)) => {
                let mut limits = Limits::default();
                if let Some(size) = env::var_os("FILE_BUFFER_KIB") {
                    limits.buffer = size
                        .to_str()
                        .and_then(|v| v.parse::<usize>().ok())
                        .and_then(|n| n.checked_mul(1024))
                        .ok_or("invalid FILE_BUFFER_KIB")?;
                }
                Self::new(
                    root.into(),
                    token.to_str().ok_or("invalid FILE_TOKEN")?,
                    limits,
                )
                .map(Some)
            }
            _ => Err("set FILE_ROOT and FILE_TOKEN together"),
        }
    }

    pub fn new(root: PathBuf, token: &str, limits: Limits) -> Result<Arc<Self>, &'static str> {
        if !root.is_absolute() || !root.is_dir() || root.parent().is_none() {
            return Err("FILE_ROOT must be an existing dedicated absolute directory");
        }
        if token.len() < 32 || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("FILE_TOKEN must contain at least 32 non-space ASCII characters");
        }
        if !(4096..=1024 * 1024).contains(&limits.buffer)
            || !(1..=1024).contains(&limits.concurrent)
        {
            return Err("invalid transfer buffer or concurrency");
        }
        let mut secret =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| "invalid FILE_TOKEN")?;
        secret.set_sensitive(true);
        Ok(Arc::new(Self {
            root,
            secret,
            limits,
            permits: Arc::new(Semaphore::new(limits.concurrent)),
            usage: OnceCell::new(),
        }))
    }

    // One bounded, non-recursive inventory on first use, shared across requests.
    async fn usage(&self) -> Result<Arc<Mutex<Usage>>, Status> {
        self.usage
            .get_or_try_init(|| async {
                let mut used = Usage::default();
                let mut entries = fs::read_dir(&self.root).await.map_err(disk_error)?;
                while let Some(entry) = entries.next_entry().await.map_err(disk_error)? {
                    if used.count >= self.limits.stored_files {
                        return Err(Status::INSUFFICIENT_STORAGE);
                    }
                    let meta = entry.metadata().await.map_err(disk_error)?;
                    if !meta.is_file() {
                        return Err(Status::SERVICE_UNAVAILABLE);
                    }
                    used.bytes = used.bytes.saturating_add(meta.len());
                    used.count += 1;
                }
                Ok(Arc::new(Mutex::new(used)))
            })
            .await
            .cloned()
    }
}

pub fn routes<S: Clone + Send + Sync + 'static>(store: Option<Arc<Store>>) -> Router<S> {
    let Some(store) = store else {
        return Router::new();
    };
    Router::new()
        .route(
            "/api/files",
            post(upload).layer::<_, std::convert::Infallible>(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/files/{id}",
            get(download)
                .delete(remove)
                .layer::<_, std::convert::Infallible>(
                    tower_http::limit::RequestBodyLimitLayer::new(16 * 1024),
                ),
        )
        .layer(TimeoutLayer::with_status_code(
            Status::REQUEST_TIMEOUT,
            store.limits.total,
        ))
        .layer(middleware::from_fn_with_state(store.clone(), authorize))
        .with_state(store)
}

async fn authorize(State(store): State<Arc<Store>>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    if headers.contains_key(header::ORIGIN) && !super::http::same_origin(headers) {
        return Status::FORBIDDEN.into_response();
    }
    let mut credentials = headers.get_all(header::AUTHORIZATION).iter();
    if !credentials
        .next()
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| super::auth::matches(store.secret.to_str().unwrap(), v))
        || credentials.next().is_some()
    {
        return (Status::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")]).into_response();
    }
    next.run(request).await
}

type Reply = Result<Response, Status>;
fn busy() -> Response {
    (Status::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "2")]).into_response()
}

// Keep only a known extension. The submitted name is never part of a path or a header.
fn mime(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "txt" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "jpg" | "jpeg" => "image/jpeg",
        "bin" => "application/octet-stream",
        _ => return None,
    })
}

fn suffix(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| mime(ext).is_some())
        .unwrap_or_else(|| "bin".into())
}

fn validate(id: &str) -> Result<&'static str, Status> {
    let (key, ext) = id.split_once('.').ok_or(Status::NOT_FOUND)?;
    if key.len() != 32
        || !key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(Status::NOT_FOUND);
    }
    mime(ext).ok_or(Status::NOT_FOUND)
}

#[derive(Serialize)]
struct Receipt {
    id: String,
    size: u64,
}

// Ownership stays with the request through the final multipart boundary. A cancelled
// future also drops this guard. File creation and rollback run on the blocking pool.
struct Pending {
    receipt: Receipt,
    part: PathBuf,
    final_path: PathBuf,
    usage: Arc<Mutex<Usage>>,
    linked: bool,
    committed: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let part = self.part.clone();
        let linked = self.linked.then(|| self.final_path.clone());
        let usage = self.usage.clone();
        let bytes = self.receipt.size;
        tokio::task::spawn_blocking(move || {
            for path in linked.iter().chain([&part]) {
                if let Err(e) = std::fs::remove_file(path)
                    && e.kind() != io::ErrorKind::NotFound
                {
                    tracing::error!("failed to remove incomplete upload");
                    return;
                }
            }
            let mut used = usage.lock().unwrap();
            used.count -= 1;
            used.bytes -= bytes;
        });
    }
}

impl Pending {
    async fn create(store: &Store, ext: String) -> Result<(Self, File), Status> {
        let usage = store.usage().await?;
        let root = store.root.clone();
        let max = store.limits.stored_files;
        tokio::task::spawn_blocking(move || {
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(|_| Status::SERVICE_UNAVAILABLE)?;
            let id = format!("{:032x}.{ext}", u128::from_ne_bytes(bytes));
            let part = root.join(format!(".{id}.part"));
            let final_path = root.join(&id);
            let mut used = usage.lock().unwrap();
            if used.count >= max {
                return Err(Status::INSUFFICIENT_STORAGE);
            }
            used.count += 1;
            drop(used);
            let file = match std::fs::File::create_new(&part) {
                Ok(f) => f,
                Err(e) => {
                    usage.lock().unwrap().count -= 1;
                    return Err(disk_error(e));
                }
            };
            Ok((
                Self {
                    receipt: Receipt { id, size: 0 },
                    part,
                    final_path,
                    usage,
                    linked: false,
                    committed: false,
                },
                File::from_std(file),
            ))
        })
        .await
        .map_err(|_| Status::INTERNAL_SERVER_ERROR)?
    }

    fn reserve(&mut self, n: u64, limits: Limits) -> Result<(), Status> {
        if n > limits.file_bytes - self.receipt.size {
            return Err(Status::PAYLOAD_TOO_LARGE);
        }
        let mut used = self.usage.lock().unwrap();
        if n > limits.disk_bytes.saturating_sub(used.bytes) {
            return Err(Status::INSUFFICIENT_STORAGE);
        }
        used.bytes += n;
        self.receipt.size += n;
        Ok(())
    }
}

async fn commit(mut files: Vec<Pending>) -> Reply {
    if files.is_empty() {
        return Err(Status::BAD_REQUEST);
    }
    // Exclusive links cannot replace existing files. Keep the guards armed until all links succeed.
    let mut files = tokio::task::spawn_blocking(move || {
        for file in &mut files {
            std::fs::hard_link(&file.part, &file.final_path).map_err(disk_error)?;
            file.linked = true;
            std::fs::remove_file(&file.part).map_err(disk_error)?;
        }
        Ok::<_, Status>(files)
    })
    .await
    .map_err(|_| Status::INTERNAL_SERVER_ERROR)??;
    for file in &mut files {
        file.committed = true;
    }
    let receipts: Vec<_> = files.iter().map(|file| &file.receipt).collect();
    Ok((Status::CREATED, Json(receipts)).into_response())
}

// Multipart drains its input until Pending. Offer one bounded slice at a time.
// The outstanding budget includes field headers and any unconsumed parser data.
struct MultipartInput {
    stream: stream::Fuse<BodyDataStream>,
    remaining: Bytes,
    read: u64,
    outstanding: usize,
    limit: u64,
    error: Status,
    yield_next: bool,
}

impl MultipartInput {
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Option<io::Result<Bytes>>> {
        if self.yield_next {
            self.yield_next = false;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        if self.remaining.is_empty() {
            match std::task::ready!(self.stream.poll_next_unpin(cx)) {
                None => return Poll::Ready(None),
                Some(Ok(frame)) => self.remaining = frame,
                Some(Err(_)) => {
                    return Poll::Ready(Some(Err(io::Error::other("body read failed"))));
                }
            }
        }
        let count = self.remaining.len().min(64 * 1024);
        self.outstanding += count;
        self.read = self.read.saturating_add(count as u64);
        if self.read > self.limit || self.outstanding > 1024 * 1024 {
            self.error = Status::PAYLOAD_TOO_LARGE;
            return Poll::Ready(Some(Err(io::Error::other("multipart limit"))));
        }
        self.yield_next = true;
        Poll::Ready(Some(Ok(self.remaining.split_to(count))))
    }
}

async fn upload(State(store): State<Arc<Store>>, request: Request) -> Reply {
    let Ok(_permit) = store.permits.clone().try_acquire_owned() else {
        return Ok(busy());
    };
    let (parts, body) = request.into_parts();
    let limits = store.limits;
    let length = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    if length.is_some_and(|n| n > limits.body_bytes) {
        return Err(Status::PAYLOAD_TOO_LARGE);
    }
    let kind = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .split(';')
        .next()
        .unwrap()
        .trim();
    let mut files = Vec::new();
    if kind.eq_ignore_ascii_case("multipart/form-data") {
        // Keep access to the stream after the closing boundary so the request
        // budget covers the epilogue and any dishonest Content-Length too.
        let source = Arc::new(Mutex::new(MultipartInput {
            stream: body.into_data_stream().fuse(),
            remaining: Bytes::new(),
            read: 0,
            outstanding: 0,
            limit: length.unwrap_or(limits.body_bytes),
            error: Status::BAD_REQUEST,
            yield_next: false,
        }));
        let reader = source.clone();
        let input = stream::poll_fn(move |cx| reader.lock().unwrap().poll(cx));
        let mut multipart =
            Multipart::from_request(Request::from_parts(parts, Body::from_stream(input)), &())
                .await
                .map_err(|_| Status::BAD_REQUEST)?;
        let invalid = |_| source.lock().unwrap().error;
        while let Some(field) = timeout(limits.idle, multipart.next_field())
            .await
            .map_err(|_| Status::REQUEST_TIMEOUT)?
            .map_err(invalid)?
        {
            if files.len() == limits.batch {
                return Err(Status::PAYLOAD_TOO_LARGE);
            }
            let ext = suffix(field.file_name().ok_or(Status::BAD_REQUEST)?);
            let chunks = field.map(|result| {
                result.map_err(invalid).inspect(|data| {
                    source.lock().unwrap().outstanding -= data.len();
                })
            });
            files.push(write_file(&store, ext, chunks).await?);
        }
        drop(multipart);
        let mut input = Arc::try_unwrap(source)
            .map_err(|_| Status::INTERNAL_SERVER_ERROR)?
            .into_inner()
            .unwrap();
        let mut tail = stream::poll_fn(|cx| input.poll(cx));
        while let Some(frame) = timeout(limits.idle, tail.next())
            .await
            .map_err(|_| Status::REQUEST_TIMEOUT)?
        {
            if frame.is_err() {
                return Err(input.error);
            }
        }
        if length.is_some_and(|n| n != input.read) {
            return Err(Status::BAD_REQUEST);
        }
    } else {
        if length.is_some_and(|n| n > limits.file_bytes) {
            return Err(Status::PAYLOAD_TOO_LARGE);
        }
        let name = parts
            .headers
            .get("x-file-name")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        let stream = body
            .into_data_stream()
            .map(|frame| frame.map_err(|_| Status::BAD_REQUEST));
        let file = write_file(&store, suffix(name), stream).await?;
        if length.is_some_and(|n| n != file.receipt.size) {
            return Err(Status::BAD_REQUEST);
        }
        files.push(file);
    }
    commit(files).await
}

async fn write_file(
    store: &Store,
    ext: String,
    mut stream: impl Stream<Item = Result<Bytes, Status>> + Unpin,
) -> Result<Pending, Status> {
    let limits = store.limits;
    let (mut pending, file) = Pending::create(store, ext).await?;
    let mut writer = BufWriter::with_capacity(limits.buffer, file);
    while let Some(frame) = timeout(limits.idle, stream.next())
        .await
        .map_err(|_| Status::REQUEST_TIMEOUT)?
    {
        let data = frame?;
        if data.len() as u64 > limits.body_bytes - pending.receipt.size {
            return Err(Status::PAYLOAD_TOO_LARGE);
        }
        pending.reserve(data.len() as u64, limits)?;
        writer.write_all(&data).await.map_err(disk_error)?;
    }
    writer.flush().await.map_err(disk_error)?;
    Ok(pending)
}

async fn remove(State(store): State<Arc<Store>>, Path(id): Path<String>) -> Reply {
    let Ok(_permit) = store.permits.clone().try_acquire_owned() else {
        return Ok(busy());
    };
    validate(&id)?;
    let usage = store.usage().await?;
    let path = store.root.join(id);
    tokio::task::spawn_blocking(move || {
        let meta = path.symlink_metadata().map_err(disk_error)?;
        if !meta.is_file() {
            return Err(Status::NOT_FOUND);
        }
        std::fs::remove_file(path).map_err(disk_error)?;
        let mut used = usage.lock().unwrap();
        used.count = used.count.saturating_sub(1);
        used.bytes = used.bytes.saturating_sub(meta.len());
        Ok(Status::NO_CONTENT.into_response())
    })
    .await
    .map_err(|_| Status::INTERNAL_SERVER_ERROR)?
}

fn range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (unit, bounds) = value.split_once('=')?;
    if size == 0 || !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (first, last) = bounds.trim().split_once('-')?;
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    if first.is_empty() {
        let suffix = number(last)?;
        return (suffix > 0).then(|| (size.saturating_sub(suffix), size - 1));
    }
    let start = number(first)?;
    let end = if last.is_empty() {
        size - 1
    } else {
        number(last)?.min(size - 1)
    };
    (start <= end).then_some((start, end))
}

async fn download(
    State(store): State<Arc<Store>>,
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Reply {
    let Ok(permit) = store.permits.clone().try_acquire_owned() else {
        return Ok(busy());
    };
    let mime = validate(&id)?;
    let path = store.root.join(&id);
    if !fs::symlink_metadata(&path)
        .await
        .map_err(disk_error)?
        .is_file()
    {
        return Err(Status::NOT_FOUND);
    }
    let mut file = File::open(path).await.map_err(disk_error)?;
    let meta = file.metadata().await.map_err(disk_error)?;
    let size = meta.len();
    let modified = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let tag = format!("\"{id}-{size:x}-{modified:x}\"");
    let mut response = Response::new(Body::empty());
    let mut length = size;
    if method == Method::GET
        && let Some(value) = headers.get(header::RANGE)
        && headers
            .get(header::IF_RANGE)
            .is_none_or(|v| v == tag.as_str())
    {
        let span = value.to_str().ok().and_then(|s| range(s, size));
        let Some((start, end)) =
            span.filter(|_| headers.get_all(header::RANGE).iter().count() == 1)
        else {
            return Ok((
                Status::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{size}"))],
            )
                .into_response());
        };
        file.seek(io::SeekFrom::Start(start))
            .await
            .map_err(disk_error)?;
        length = end - start + 1;
        *response.status_mut() = Status::PARTIAL_CONTENT;
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{size}").parse().unwrap(),
        );
    }
    let h = response.headers_mut();
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::ETAG, tag.parse().unwrap());
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CONTENT_LENGTH, length.into());
    h.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"{id}\"").parse().unwrap(),
    );
    if method == Method::GET && length > 0 {
        *response.body_mut() = stream_file(file, length, store.limits, permit);
    }
    Ok(response)
}

// One slot allows a single disk read ahead. A blocked client cannot retain a file
// or a permit forever, even when the HTTP transport stops polling the response.
fn stream_file(
    mut file: File,
    mut left: u64,
    limits: Limits,
    permit: OwnedSemaphorePermit,
) -> Body {
    let (tx, rx) = mpsc::channel::<io::Result<Bytes>>(1);
    tokio::spawn(async move {
        let _permit = permit;
        let send = async {
            while left > 0 {
                let slot = match timeout(limits.idle, tx.reserve()).await {
                    Ok(Ok(slot)) => slot,
                    Ok(Err(_)) => break,
                    Err(_) => {
                        tracing::warn!("download peer stalled");
                        break;
                    }
                };
                let n = left.min(limits.buffer as u64) as usize;
                let mut chunk = vec![0; n];
                if let Err(e) = file.read_exact(&mut chunk).await {
                    tracing::warn!("download read failed after sending headers");
                    slot.send(Err(e));
                    break;
                }
                slot.send(Ok(chunk.into()));
                left -= n as u64;
            }
        };
        if timeout(limits.total, send).await.is_err() {
            tracing::warn!("download deadline reached");
        }
    });
    Body::from_stream(stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|frame| (frame, rx))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_ranges() {
        for (s, span) in [
            ("bytes=2-8", Some((2, 8))),
            ("bytes=4-", Some((4, 9))),
            ("bytes=-4", Some((6, 9))),
            ("bytes=-30", Some((0, 9))),
            ("bytes=8-99", Some((8, 9))),
            ("bytes=9-8", None),
            ("bytes=10-", None),
            ("bytes=-0", None),
            ("bytes=1-2,4-5", None),
        ] {
            assert_eq!(range(s, 10), span);
        }
        assert_eq!(range("bytes=0-", 0), None);
    }
}
