# Private streaming transfers

The optional API reads and writes the same server directory. Copying, replacing or moving a release binary leaves that directory alone. Neither uploads nor credentials enter the embedded assets, public HTTP cache or frontend bundle.

## Enable the example

Create a dedicated directory on a local filesystem supporting hard links, such as NTFS or ext4. Give only the service identity access. Keep it outside the checkout, deployment directory, web root and proxy aliases. Supply both environment variables to the application process. A missing pair disables the routes. An incomplete pair, relative path, missing directory or invalid token fails startup.

Linux example for the service user, assuming the parent directory is writable. Provision `FILE_TOKEN` through your service environment or secret manager. For a one-session local test, use `export FILE_TOKEN="$(openssl rand -hex 32)"`.

```sh
export FILE_ROOT=/srv/strata/files
install -d -m 700 "$FILE_ROOT"
./rust-axum-react-x86_64 --port 3000
```

Windows PowerShell example with `FILE_TOKEN` already supplied to the process.

```powershell
$env:FILE_ROOT = 'D:\StrataData\files'
New-Item -ItemType Directory -Force -Path $env:FILE_ROOT
.\build\rust-axum-react-x64.exe
```

Choose a random token with at least 32 printable, non-space ASCII characters. Restart after changing the path or rotating the token. To migrate a store, stop its writer, copy the private directory preserving file IDs and permissions, change `FILE_ROOT` and restart. An empty destination starts a new store. Files have no dependency on the executable path or current working directory.

Open `/admin/files` or `/account/files`. Enter the token, select one file for raw upload or several for multipart. The browser reports upload progress with XMLHttpRequest. Cancel aborts the current transfer. Save to disk uses a file picker, Fetch and a writable stream in supporting browsers on secure origins or localhost. Other clients can use an authenticated CLI. Keep the receipt IDs for later use. The form clears on unmount and never stores the token in a URL or browser storage.

The example uses a shared operator credential. It authorizes upload, download and deletion of **any** managed ID. Never distribute it as a public application secret. A multi-user application should replace `authorize` with its own authenticated principal and check ownership for each operation. Reject untrusted file types or scan them before sharing according to the application's needs. See the [OWASP file upload guide](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html).

## HTTP examples

These Bash commands use a separate client shell with `FILE_TOKEN` set. They assume an existing `sample.pdf` and `note.txt`. The helper supplies the credential via stdin. The request body comes from the named input file.

```sh
url=http://127.0.0.1:3000/api/files
files() {
  printf 'Authorization: Bearer %s\n' "$FILE_TOKEN" | curl -fsS -H @- "$@"
}
files -H 'Content-Type: application/octet-stream' -H 'X-File-Name: sample.pdf' \
  --data-binary @sample.pdf "$url" > receipt.json
id=$(jq -er '.[0].id' receipt.json)
files -F 'files=@sample.pdf' -F 'files=@note.txt' "$url"
files -I "$url/$id"
files --range 0-1023 -o first.bin "$url/$id"
files -o saved.pdf "$url/$id"
```

`POST /api/files` returns 201 with an array of `{id,size}` entries. Store these IDs in your own application. Only a known extension survives the submitted name. Unknown types use `.bin` and `application/octet-stream`. MIME reflects this allowlist. It does not validate file contents. All downloads use `attachment`, `nosniff` and `no-store`. No public listing or raw path endpoint exists.

`HEAD` reports the size, strong ETag and range capability. `GET` supports one byte range, including open-ended and suffix forms. A satisfiable match returns 206. Malformed, multiple or unsatisfiable ranges return 416 with `Content-Range: bytes */size`. A stale `If-Range` causes a full 200 response. Keep files immutable and use a new ID for replacements. Keep the ETag returned with the original partial response. A client must append only after checking for 206 and the expected start offset. The following example illustrates [HTTP range semantics](https://datatracker.ietf.org/doc/html/rfc9110#section-14) for a file larger than 1024 bytes.

```sh
files -D original.headers -r 0-1023 -o partial.pdf "$url/$id"
etag=$(awk 'tolower($1)=="etag:" {sub(/\r$/, "", $2); print $2}' original.headers)
offset=$(wc -c < partial.pdf)
code=$(files -H "If-Range: $etag" -r "$offset-" -D resumed.headers \
  -o remainder -w '%{http_code}' "$url/$id")
if [ "$code" = 206 ] && grep -iq "^content-range: bytes $offset-" resumed.headers; then
  cat remainder >> partial.pdf
elif [ "$code" = 200 ]; then
  mv remainder partial.pdf
fi
cmp sample.pdf partial.pdf
```

Use `files -X DELETE "$url/$id"` to delete that file. Success returns 204. Retrying an interrupted upload starts a new request. Upload resume is outside this example.

## Limits and failure handling

| Default | Scope |
| --- | --- |
| 3 GiB | Per file |
| 4 GiB | Whole upload including multipart overhead |
| 8 GiB and 256 files | Single store, including in-progress reservations |
| 8 files | One multipart request |
| 4 transfers | Shared semaphore, overload returns 429 with Retry-After |
| 30 seconds | Idle input, field wait or blocked download channel |
| 1 hour | Upload deadline and download stream deadline |
| 64 KiB | Write buffer and download chunk size, `FILE_BUFFER_KIB` accepts 4–1024 |

Customize `Limits` in [transfers.rs](../src/framework/transfers.rs) and pass it to `Store::new` when composing an app. For example, `Limits { file_bytes: 32 << 20, body_bytes: 34 << 20, concurrent: 2, ..Limits::default() }`. The first upload or deletion inventories the single flat directory within the file-count limit. Only one application process may write to it. Avoid manual edits, links and unrelated files. Use volume quotas for a hard limit on physical storage, including deleted files held open by readers.

Axum's [streaming multipart fields](https://docs.rs/axum/latest/axum/extract/multipart/struct.Field.html) and Tokio file I/O keep file size independent of buffer size. A bounded input adapter limits unconsumed parser data to 1 MiB. Byte counters apply even with absent or incorrect lengths. One download slot limits read-ahead. There is no periodic cleanup task. Under backpressure the disk reader waits. A disconnected receiver releases the sender. After response headers, read failures end the body and log a generic error. Clients should validate the length before accepting a file.

An exclusive temporary file protects against overwrites. Pending files stay guarded until the whole batch succeeds. Hard links publish complete files under unpredictable IDs. Failed, timed out and disconnected uploads schedule rollback on the blocking pool. A crash or forced process termination can interrupt cleanup. Inspect hidden `.part` files with the writer stopped before removing abandoned transfers. Crash-atomic multi-file transactions are outside this store.

## NGINX

Add a specific location to the existing [reverse proxy](deployment.md#reverse-proxy-contract). Preserve the validated public authority. See [NGINX proxy buffering](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_request_buffering) for the HTTP/1.1 requirement on chunked request bodies.

```nginx
location ^~ /api/files {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $http_host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header Connection "";
    proxy_request_buffering off;
    proxy_buffering off;
    proxy_cache off;
    client_max_body_size 4g;
    client_body_timeout 30s;
    proxy_send_timeout 60s;
    proxy_read_timeout 3600s;
    send_timeout 60s;
}
```

Keep the normal body and timeout policy for other routes. Align the edge ceiling with the application limit including multipart overhead. A rejection at the proxy can have its own error body. Terminate public TLS at the proxy and avoid recording authorization headers. No proxy configuration is installed by the executable.
