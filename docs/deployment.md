# Build, deployment and security

## Development to release

1. Install stable Rust, a native toolchain and Node.js 22.22+ with npm. Run `npm ci`. Use `rustup target add x86_64-unknown-linux-musl` before the production packaging command.
2. Start `npm run dev` and open the application port. For HTML builds the JS launcher starts Vite on its own loopback port and passes it to debug Rust. Use the same host spelling as the printed URL so the development CORS origin matches. Vite serves frontend modules and CSS. Edit the frontend and reload if a change requires it. Restart the command for Rust and Askama changes.
3. Edit the trusted `config.json` to set `port`, `vitePort` and script bodies. The two ports must be different integers in 1–65535. `package.json` exposes standard npm names. `scripts/run.mjs` executes the corresponding local command. Extra commands can be invoked with `node scripts/run.mjs name`. Never use user input to construct the script text.
4. Run `npm run build`. On Windows x64 the build script first invokes the native MSVC release build and then the x86_64 Linux musl build. On Linux it builds the Linux target. `npm start` is for running from a checkout. For deployment run the packaged executable directly.

For a backend-only build, set `html` to false or run `cargo build --locked --release --no-default-features`. Cargo reads the port and mode defaults and skips Node. When HTML is enabled, `build.rs` watches the frontend, templates, config, npm manifests, Vite config and embed script. It runs Vite using the installed package, consumes that build's output in memory and generates an asset table in Cargo's `OUT_DIR`. A failed build stops Cargo. It never picks up stale `dist/` files. Both executables embed the configured default port. The debug Vite override has no effect in release mode.

The linker includes compiled Askama code, typed Rust handlers, JS chunks, Tailwind CSS, one Latin Manrope variable font, SVGs and browser license notices. Embed additional static assets by importing them from JS or CSS, and extend the explicit MIME map in `scripts/embed.mjs` if necessary. User uploads and database rows stay outside the program.

The release profile uses Cargo's optimized release defaults with thin LTO, one codegen unit and symbol stripping. This favors a smaller deployment and cross-module optimization at the cost of longer builds. The project selects the static MSVC runtime for Windows x64. The Linux target uses Rust's bundled linker and musl. Both still need the host OS and normal system services such as DNS. Linux files copied from Windows may need `chmod +x`. Do not deploy the x86_64 executable to ARM machines.

## Runtime contract

| Input | Behavior |
| --- | --- |
| `-p 8080`, `--port 8080`, `--port=8080` | Highest priority for this process, accepts one port in 1–65535 |
| `port` in `config.json` | Read beside the executable, then at the project root for binaries in `build/`, then from the embedded default |
| `host` | IP bind address. Default `127.0.0.1`. `0.0.0.0` accepts IPv4 on all interfaces. Restrict network access before using it |
| `html`, `api`, `webSockets`, `authentication` | [Startup switches](../README.md#choose-a-server). The full distribution defaults to all enabled |
| `AUTH_USERS`, `AUTH_SESSION_SECONDS` | Optional [local accounts and TTL](auth.md), only read with authentication enabled |
| `TRACE_HTTP=1` | Enable Tower HTTP debug spans with method and matched route |
| `workerThreads` | Optional integer, default 0 for automatic sizing. Positive counts are capped at available capacity |
| `FILE_ROOT` and `FILE_TOKEN` | Enable the [private external store](transfers.md) together. Omit both to disable it |
| `FILE_BUFFER_KIB` | Optional per-stream buffer size, 4–1024 KiB, default 64 |
| `--version`, `--help` | Print the version or usage without starting a server |
| `vitePort` in `config.json` | Development assets, initially 5173 |
| `DATABASE_URL` | Optional PostgreSQL connection. An invalid configured connection stops startup |
| `DEMO_WRITES=1` | Enable the local in-memory example without a database |
| `VITE_DEV` | Internal debug-only port set by the dev launcher |

A standalone executable looks for `config.json` beside itself. For `build/`, `target/debug/` and `target/release/` it can also use the project root. The first existing file wins. There is no search of arbitrary working directories. An invalid or unreadable file stops startup. Port flags override the port and still read the worker setting. Commands from the file are never executed by the binary.

```json
{"port":8080,"workerThreads":2}
```

Both fields are optional at runtime. Restart to apply changes. Without a port the embedded default is used (3000 here). A source build refreshes that default. A missing file, omitted worker setting or zero selects [available_parallelism](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html), falling back to one if detection fails. A value above capacity logs a warning. Startup prints available, configured and active counts before building the [Tokio multi-thread runtime](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html). The count applies to asynchronous workers only. Blocking file I/O, other process threads and CPU affinity remain independent.

Keep secrets in the process environment. Never put secrets in frontend sources or the public config. A production process can run as an unprivileged user with a single executable in its directory. Send SIGTERM or Ctrl+C before replacing it. The in-memory cache and live sessions start empty on the next launch. For rolling deployments, make sure older hashed chunk URLs remain available to already open browser sessions or plan a client refresh.

## Reverse proxy contract

Keep Axum on `127.0.0.1:3000` with HTTP. Serve the application at the origin root. Use a single local proxy. Only forwarding metadata from a loopback TCP peer is trusted. Keep other local processes trusted and prevent direct network access to this port. Keep the public hostname at the proxy, validate incoming Host there and overwrite incoming proxy fields. No proxy list, domain, TLS key or base URL is required in the application.

### NGINX

Start with [the complete nginx.conf](nginx.conf). Replace `example.org`, the two certificate paths and, if needed, the upstream port. Check `nginx -t` before reload. Unknown hosts are refused. Pass the original Host including any public non-default port, set `X-Forwarded-Proto` from the external scheme, and preserve the browser Origin. The sample overwrites the forwarded host and client IP and clears alternate forwarding fields. Use [HTTP/1.1 upgrade headers](https://nginx.org/en/docs/http/websocket.html) and the dedicated [file locations](transfers.md#nginx). TLS ends at NGINX. Do not cache personalized responses, file requests or HTMX variants at the edge.

The application accepts one [Forwarded](https://datatracker.ietf.org/doc/html/rfc7239) element or the corresponding X headers. Mismatched host, IP or scheme sources fail closed. For appended X-Forwarded-For it uses only the last hop. Forwarded fields from other peers are discarded. HTTPS requests produce HTTPS canonical links and Secure authentication cookies. Redirects use local paths. For a remote reverse proxy put its trusted local connector on this host. Do not trust arbitrary Internet headers.

### Cloudflare

For an arbitrary local port, point a [published Cloudflare Tunnel application](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/routing-to-tunnel/protocols/) at `http://127.0.0.1:3000` using cloudflared on the same host. Leave the [HTTP Host override](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/origin-parameters/) empty. Enforce HTTPS for visitors. Preserve [X-Forwarded-Proto and the client address](https://developers.cloudflare.com/fundamentals/reference/http-headers/). Keep [WebSockets](https://developers.cloudflare.com/network/websockets/) enabled. Use a cache rule limited to public static assets. Check that the signed cookie is Secure, that a protected page can sign in and that the browser opens `wss:` sockets. Never grant access based on a client-supplied CF header.

For ordinary proxied DNS use [supported ports](https://developers.cloudflare.com/fundamentals/reference/network-ports/) and [Full (strict)](https://developers.cloudflare.com/ssl/origin-configuration/ssl-modes/full-strict/) to a local TLS terminator such as NGINX. Lock down the origin. Restore real addresses only from authenticated edge traffic before passing them on. Otherwise rate limiting may group visitors by proxy. A provider's [body-size limit](https://developers.cloudflare.com/support/troubleshooting/http-status-codes/4xx-client-error/error-413/) and timeouts still apply. A single upload above the plan limit needs a separate secured ingress or an application-level chunk protocol.

## Security review

- Askama escapes text, metadata and props. React renders the WebSocket reply as text. The head helper uses DOM operations. HTMX script evaluation, swapped scripts and injected indicator styles are disabled. The release CSP permits same-origin resources, prevents embedding and blocks objects and base URL changes. Local Vite development adds its specific port and style support.
- Dynamic responses default to `Cache-Control: no-store`. Hashed assets use a one-year immutable policy, explicit content types, weak validators shared across content codings, `Vary: Accept-Encoding` and prebuilt gzip when beneficial. Separate `Vary` fields cover SSR representations. Do not override them with a blanket proxy cache.
- For ordinary routes Tower limits request bodies to 16 KiB and bounds handler execution to ten seconds. These limits do not govern upgraded WebSockets or the entire lifetime of a TCP connection. The socket loop and [file routes](transfers.md#nginx) have dedicated limits. SQLx binds values and has separate timeouts.
- Browser origin checks help with unwanted cross-origin requests. A non-browser client can supply an origin. The live demo uses a random session identifier in an HttpOnly, SameSite=Strict cookie. The cookie adds Secure for an HTTPS request origin forwarded by the trusted proxy. This anonymous example has no login or role checks. Authorize real data access at upgrade time and before mutations. Avoid wildcard credentialed CORS.
- Logging uses tracing fields for the matched route, method, status and debug duration. Client responses omit internal errors. Keep request bodies, connection strings and auth material out of logs. Dependency scans are point-in-time checks and cannot establish the absence of all vulnerabilities.

## Release verification

Run the [test matrix](testing.md). Review `git status`, both lockfiles, tracked files and secrets. Build on Windows x64. Verify that `build/` contains only `rust-axum-react-x64.exe` and `rust-axum-react-x86_64`. Compare local SHA-256 values with the GitHub release asset digests. The [Ubuntu workflow](../.github/workflows/ubuntu-release.yml) downloads the Linux asset, checks the digest and version and starts it on Ubuntu 26.04 x64 with an empty environment. It probes HTML, assets, API-only login and logout, Persian and workspace fragments, live markup, slug titles, runtime config, both port flags, the worker override, pagination, status codes, external storage, multipart, ranges and graceful termination. It can be rerun manually with the same tag.

References include [Vite backend integration](https://vite.dev/guide/backend-integration), [Rust target support](https://doc.rust-lang.org/rustc/platform-support.html), [OWASP WebSocket guidance](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html) and [OWASP CSRF guidance](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html).
