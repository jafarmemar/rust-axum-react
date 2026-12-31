//! Accept a single forwarding hop over loopback before any route reads HTTP headers.
use axum::{
    extract::{ConnectInfo, Request},
    http::{HeaderMap, HeaderValue, header, uri::Authority},
};
use std::net::{IpAddr, SocketAddr};

#[derive(Clone, Copy)]
pub struct ClientIp(pub IpAddr);

pub struct Proxy {
    bind: SocketAddr,
    local: [String; 2],
}

const FORWARDING: [&str; 6] = [
    "forwarded",
    "x-forwarded-for",
    "x-real-ip",
    "x-forwarded-host",
    "x-forwarded-proto",
    "cf-connecting-ip",
];

fn authority(value: &str) -> Option<Authority> {
    if value.len() > 260
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
    {
        return None;
    }
    let a: Authority = value.parse().ok()?;
    if a.host().is_empty() || (a.host().len() != value.len() && a.port_u16().is_none()) {
        return None;
    }
    Some(a)
}

fn single<'a>(h: &'a HeaderMap, key: &str) -> Result<Option<&'a str>, ()> {
    let mut values = h.get_all(key).iter();
    let first = values
        .next()
        .map(|v| v.to_str().map_err(|_| ()))
        .transpose()?;
    if values.next().is_some() || first.is_some_and(|v| v.contains(',')) {
        return Err(());
    }
    Ok(first)
}

fn ip(value: &str) -> Result<IpAddr, ()> {
    value
        .parse()
        .or_else(|_| value.parse::<SocketAddr>().map(|v| v.ip()))
        .or_else(|_| {
            value
                .strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .and_then(|v| v.parse().ok())
                .ok_or(())
        })
}

fn agree<T: PartialEq>(out: &mut Option<T>, value: T) -> Result<(), ()> {
    if out.as_ref().is_some_and(|old| old != &value) {
        return Err(());
    }
    *out = Some(value);
    Ok(())
}

impl Proxy {
    pub fn new(bind: SocketAddr) -> Self {
        Self {
            bind,
            local: [bind.to_string(), format!("localhost:{}", bind.port())],
        }
    }

    fn local_host(&self, host: &str) -> bool {
        if self.local.iter().any(|local| local == host) {
            return true;
        }
        if self.bind.port() == 80 && (host == "localhost" || host == self.bind.ip().to_string()) {
            return true;
        }
        self.bind.ip().is_unspecified()
            && authority(host).is_some_and(|a| {
                a.port_u16().unwrap_or(80) == self.bind.port() && ip(a.host()).is_ok()
            })
    }

    pub(crate) fn normalize(&self, req: &mut Request) -> Result<ClientIp, ()> {
        let peer = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|v| v.0.ip());
        let h = req.headers_mut();
        let host = single(h, "host")?.ok_or(())?;
        // The common direct path never parses or rewrites forwarding fields.
        if !h.keys().any(|key| FORWARDING.contains(&key.as_str())) {
            return self
                .local_host(host)
                .then_some(ClientIp(peer.unwrap_or(self.bind.ip())))
                .ok_or(());
        }
        let mut client = peer;
        let mut forwarded_host = None;
        let mut https = false;
        let mut proxied = false;
        if peer.is_some_and(|addr| addr.is_loopback()) {
            let mut external = single(h, "x-forwarded-host")?;
            let mut scheme = single(h, "x-forwarded-proto")?;
            // Only the final hop can supply the client address. Never trust a
            // visitor-controlled prefix on an appended X-Forwarded-For chain.
            let mut addr = h
                .get("x-forwarded-for")
                .map(|v| {
                    ip(v.to_str()
                        .map_err(|_| ())?
                        .rsplit(',')
                        .next()
                        .unwrap_or("")
                        .trim())
                })
                .transpose()?;
            if h.get_all("x-forwarded-for").iter().nth(1).is_some() {
                return Err(());
            }
            if let Some(real) = single(h, "x-real-ip")? {
                agree(&mut addr, ip(real)?)?;
            }
            if let Some(line) = single(h, "forwarded")? {
                for part in line.split(';') {
                    let (key, raw) = part.trim().split_once('=').ok_or(())?;
                    let raw = raw.trim();
                    let value = raw
                        .strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .unwrap_or(raw);
                    match key.trim().to_ascii_lowercase().as_str() {
                        "for" => agree(&mut addr, ip(value)?)?,
                        "proto" => agree(&mut scheme, value)?,
                        "host" => agree(&mut external, value)?,
                        _ => {}
                    }
                }
            }
            if !matches!(scheme, None | Some("http" | "https")) {
                return Err(());
            }
            proxied = scheme.is_some();
            https = scheme == Some("https");
            if proxied && authority(host).is_none() {
                return Err(());
            }
            if let Some(name) = external {
                if !proxied {
                    return Err(());
                }
                if !name.eq_ignore_ascii_case(host) {
                    if !self.local_host(host) || authority(name).is_none() {
                        return Err(());
                    }
                    forwarded_host = Some(HeaderValue::from_str(name).map_err(|_| ())?);
                }
            }
            if proxied {
                client = addr.or(peer);
            }
        }
        if !proxied && !self.local_host(host) {
            return Err(());
        }
        for key in FORWARDING {
            h.remove(key);
        }
        if let Some(value) = forwarded_host {
            h.insert(header::HOST, value);
        }
        if https {
            h.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        }
        Ok(ClientIp(client.unwrap_or(self.bind.ip())))
    }
}
