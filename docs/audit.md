# v1.0.0 regression audit

Scope on 2026-12-31 covers the public starter at `8200cf1` and its replacement. The version stays at 1.0.0. The [measurement report](performance.md) identifies the exact binaries. [Testing](testing.md) covers reproduction.

## Capability inventory

| Area | Implementation and checks |
| --- | --- |
| 1. Startup and CLI | `main.rs`, `config.rs`. Embedded and sibling settings, host, port priority, automatic CPU count, 1–4 workers, clamping, rejected values and isolated execution without Node |
| 2. Route composition | `lib.rs`, `app/mod.rs`. Independent switches, API-only, WebSocket-only and both together, no implicit HTML fallback, no registration of disabled private routes |
| 3. SSR | `pages.rs`, `pages/` and Askama layouts. Full documents, main fragments, product outlet and paginated batches, escaping and direct reload |
| 4. Metadata | `head.rs` and `head.js`. Site, template and slug priority, title, robots, canonical, Open Graph, language, direction and omitted attributes on restoration |
| 5. Navigation | `site.js`, `scroll.js`. HTMX swaps between families, note and header lifetime, Back/Forward, no speculative requests, native links, failed or aborted requests |
| 6. Islands | `frontend/islands`. Visibility loading, lazy import cancellation, shared counter, cleanup and repeated navigation |
| 7. Workspaces | `frontend/apps`. Public and protected deep links, nested React Router state, refresh, settings success and failure |
| 8. Feeds and images | `feed.js`, `Catalogue.jsx` and catalogue templates. JSON and HTML batching, retries, cancellation, scroll loading, pagination without JS, responsive lazy images |
| 9. Assets | `build.rs`, `embed.mjs`, `assets.rs`. JS, Tailwind, notices, content types, cache headers, compression, 304, HTML-free build with no frontend source |
| 10. JSON and errors | `api.rs` and `http.rs`. Parameters, validation, status codes, 404/405/413/500, header preservation and sanitization |
| 11. Cache | `cache.rs` and `services.rs`. Representation keys, hits, bounded capacity, bypass, concurrent readers, cancellation, successful and failed writes, invalidation while loading |
| 12. PostgreSQL | `framework/database/mod.rs`, `app/repository.rs` and `src/framework/database/auth.sql`. No database, startup failure, isolated live queries, commit, rollback, timeout, statement counts and notifications |
| 13. Authentication | `auth.rs`, `auth/postgres.rs`. Fresh salts, login, invalid password, throttle, session rotation, old-token replay, multiple sessions, expiry, logout and revocation |
| 14. Authorization | `access.rs` and `access/admin.rs`. Empty and multiple roles, grant replacement, denied actions, ownership and immediate refresh of permissions |
| 15. Cookie and CSRF flows | `access/forms.rs`, `Session.jsx` and browser tests. Native forms, HTMX and Fetch, local destinations, external redirect rejection, wrong or absent token and Origin |
| 16. WebSockets | `app/websocket/live.rs` and `app/websocket.rs`. Origin, echo, broadcast, anonymous quantity isolation, reconnect, signed handshake and expiry, revocation, limits and shutdown |
| 17. File storage | `transfers.rs` and `Files.jsx`. External directory retained across executable replacement, raw and multipart, quota, disconnect, cancellation, validators, range and hash checks |
| 18. Edge and packaging | `proxy.rs` and `nginx.conf`. Remote spoof rejection, loopback forwarding, HTTPS, redirect, canonical, private cookies, WebSockets and streaming. PE x64 and static ELF64 inspected |

## Route and application link inventory

44 distinct path patterns. A workspace's optional final slash and automatic HEAD support on GET do not increase that count. File routes require the external store. WebSocket GET entries denote upgrade requests.

| Count | Method and path | Expected contract |
| --- | --- | --- |
| 7 | GET `/`, `/about`, `/products`, `/products/{slug}`, `/blog`, `/blog/{slug}`, `/live` | Public. Blog index redirects permanently to `/blog/on-demand`. Live requires sockets |
| 3 | GET/POST `/login`, GET `/profile`, POST `/logout` | Sign-in challenge, protected profile and CSRF-checked sign-out |
| 12 | GET each of `/workspace`, `/admin`, `/account` with no suffix or `/settings`, `/catalogue`, `/files` | Public, `admin.access`, `account.access` respectively. Each supports a trailing slash. Unknown suffixes return 404 |
| 5 | GET `/assets/{name}`, `/images/stack.svg`, `/images/{kind}/{number}`, `/favicon.svg`, `/frontend-notices.txt` | Embedded assets and compact/module image sizes |
| 3 | GET `/api/products`, `/api/products/{slug}`, GET/PUT `/api/settings` | Public reads. The sample write is local, opt-in and disabled with PostgreSQL |
| 6 | GET `/api/auth/csrf`, POST `/api/auth/login`, GET `/api/auth/me`, POST `/api/auth/logout`, GET `/api/auth/sessions`, DELETE `/api/auth/sessions/{id}` | Pre-login challenge and signed, owner-bound operations |
| 2 | GET `/api/admin/users`, PUT `/api/admin/users/{id}/roles` | Group and method permissions |
| 2 | POST `/api/files`, GET/HEAD/DELETE `/api/files/{id}` | Independent bearer credential, 201, 200, 206, 416 and deletion |
| 4 | GET `/ws`, `/ws/public`, `/ws/private`, `/ws/account` | Echo, shared price, anonymous per-session quantity and signed account |

A packaged Windows crawl requested 43 concrete paths, repeated the HTML paths as fragments and followed 93 distinct rendered href/src destinations. Samples included all three blog slugs, both catalogue pages, example-product, module-42, module-1000000, both image formats, workspace suffixes and static entry points. Playwright also followed dynamically created links, feed queries and imported chunks. The million virtual records share one bounded route. The checks sample records and validate limits.

## Link verification

The Windows package returned the expected responses for every direct path and rendered destination below. The checker also resolved the local destinations and heading IDs across eleven Markdown files and fetched the external HTTPS documents, including their referenced anchors. All 57 local and 33 external destinations resolved. The clone URL was checked using Git. Loopback and example origins are deployment placeholders.

<details>
<summary>Application paths and destinations</summary>

- The 43 direct checks include `/`, `/about`, `/blog/on-demand`, `/blog/navigation`, `/blog/fa`, `/products`, `/products?page=2`, `/products/example-product`, `/products/module-42`, `/products/module-1000000`, `/live`, `/login`, `/favicon.svg`, `/images/stack.svg`, `/frontend-notices.txt`, `/api/products?offset=10&limit=5`, `/api/products/module-1000000`, `/api/settings`, `/profile` plus the twelve workspace paths listed above, each with and without a final slash.
- The 93 rendered destinations comprise `/favicon.svg`, `/frontend-notices.txt`, `/assets/style-wXctZqir.css`, `/assets/site-BsxMKBGD.js`, `/products`, `/blog/on-demand`, `/about`, `/admin`, `/products/example-product`, `/images/stack.svg`, `/account`, `/api/products`, `/live`, `/workspace`, `/blog/navigation`, `/blog/fa`, `/products?page=2`, `/products?page=3`, product links for modules 1–35, 43 and 1000000, and image links for modules 0–35, 42 and 1000000. The entry asset hashes apply to this build.

</details>

<details>
<summary>Local files and headings from the repository root</summary>

- **Root** `.github/workflows/ubuntu-release.yml`, `AGENTS.md`, `README.md#choose-a-server`, `build.rs`, `config.json`
- **docs** `docs/architecture.md`, `docs/audit.md`, `docs/auth.md`, `docs/auth.md#postgresql`, `docs/auth.md#route-groups-and-middleware`, `docs/auth.md#try-a-local-account`, `docs/data.md`, `docs/deployment.md`, `docs/deployment.md#reverse-proxy-contract`, `docs/deployment.md#runtime-contract`, `docs/nginx.conf`, `docs/performance.md`, `docs/rendering.md`, `docs/testing.md`, `docs/transfers.md`, `docs/transfers.md#nginx`
- **frontend** `frontend/apps/main.jsx`, `frontend/apps/pages/Catalogue.jsx`, `frontend/components/Session.jsx`, `frontend/site.js`
- **scripts** `scripts/bench-files.mjs`, `scripts/bench.mjs`, `scripts/embed.mjs`
- **src** `src/app/access.rs`, `src/app/access/admin.rs`, `src/app/access/api.rs`, `src/app/access/forms.rs`, `src/app/api.rs`, `src/app/pages.rs`, `src/app/pages/blog.rs`, `src/app/pages/products.rs`, `src/app/pages/workspace.rs`, `src/app/repository.rs`, `src/app/services.rs`, `src/app/websocket.rs`, `src/app/websocket/live.rs`, `src/framework/auth.rs`, `src/framework/auth/postgres.rs`, `src/framework/database/auth.sql`, `src/framework/database/mod.rs`, `src/framework/http.rs`, `src/framework/transfers.rs`, `src/lib.rs`
- **templates** `templates/components/catalogue.html`, `templates/components/footer.html`, `templates/components/header.html`, `templates/components/login-form.html`, `templates/errors/status.html`, `templates/pages/auth/profile.html`, `templates/pages/products/index.html`
- **tests** `tests/browser/auth.spec.js`, `tests/database.rs`

</details>

<details>
<summary>External documents by host</summary>

- **askama.rs** `/en/latest/template_syntax.html`
- **cheatsheetseries.owasp.org** `/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html`, `/cheatsheets/File_Upload_Cheat_Sheet.html`, `/cheatsheets/Password_Storage_Cheat_Sheet.html`, `/cheatsheets/Session_Management_Cheat_Sheet.html`, `/cheatsheets/WebSocket_Security_Cheat_Sheet.html`
- **datatracker.ietf.org** `/doc/html/rfc7239`, `/doc/html/rfc9110#section-14`
- **developers.cloudflare.com** `/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/origin-parameters/`, `/cloudflare-one/networks/connectors/cloudflare-tunnel/routing-to-tunnel/protocols/`, `/fundamentals/reference/http-headers/`, `/fundamentals/reference/network-ports/`, `/network/websockets/`, `/ssl/origin-configuration/ssl-modes/full-strict/`, `/support/troubleshooting/http-status-codes/4xx-client-error/error-413/`
- **developers.google.com** `/search/docs/crawling-indexing/javascript/lazy-loading`
- **doc.rust-lang.org** `/rustc/platform-support.html`, `/std/thread/fn.available_parallelism.html`
- **docs.rs** `/askama/latest/askama/derive.Template.html`, `/axum/latest/axum/extract/multipart/struct.Field.html`, `/axum/latest/axum/extract/ws/struct.WebSocketUpgrade.html`, `/sqlx/latest/sqlx/pool/struct.PoolOptions.html`, `/tokio/latest/tokio/runtime/struct.Builder.html`
- **github.com** `/jafarmemar/rust-axum-react/releases`
- **htmx.org** `/docs/#history`
- **nextjs.org** `/docs/app/api-reference/components/image`, `/docs/app/getting-started/images`
- **nginx.org** `/en/docs/http/ngx_http_proxy_module.html#proxy_request_buffering`, `/en/docs/http/websocket.html`
- **react.dev** `/reference/react-dom/client/createRoot`
- **reactrouter.com** `/api/declarative-routers/BrowserRouter`
- **tailwindcss.com** `/docs/detecting-classes-in-source-files`
- **vite.dev** `/guide/backend-integration`

</details>

## Findings and corrections

- Previous admin/account demos were public. These exact paths now require grants. Anonymous clients use `/workspace`. A disabled feature no longer leaves a visible target or a public copy of a protected handler.
- An early backend-only build still referenced two SVG files. The HTML compilation boundary now excludes those imports, pages, templates and rendering code. A scratch development checkout with no frontend or template directory answered JSON and WebSocket echo on its configured port with no Vite listener.
- Old tests assumed a trusted scheme without a known peer. Tests now exercise loopback and remote connections separately. Unknown external authorities are rejected by the NGINX default server. The first local TLS fixture used an IP without SNI. Using the certificate hostname exercised virtual host selection.
- NGINX rejected an oversized buffer combination. The revised download location passed `nginx -t`. The HTTPS check covered a 308 redirect, a 32 MiB chunked upload, HEAD, If-Range 200/206, digest verification, both disconnects and cleanup. Trace output excluded marker query values and bearer credentials.
- The initial full proxy suite found a delayed scroll reset and an ambiguous workspace locator. Removing the redundant HTMX scroll action left the history owner in charge. The header test now targets the exact accessible name. Both cases passed four repeated runs each.
- Login now rechecks the verified password hash under the PostgreSQL row lock. Role changes and session invalidation were checked across two auth instances. No shared identity cache is involved.
- The reorganization kept the crate entry points, grouped handlers by route family, moved pool and schema into `src/framework/database/`, and split shared HTML and workspace views. Updated imports, Askama paths, SQL includes and documentation accompany the moves. The guides now point to the public workspace, protected groups, standalone modes and a single full proxy example. The Askama reference was updated to its canonical destination.

## Verification and limits

The default Rust suite passed 28 active tests. The backend-only suite passed 15. Two opt-in database tests ran separately against an isolated PostgreSQL cluster. Formatting, strict Clippy for both feature sets, npm clean installation, lint, dependency audits, frontend bundle and both release builds were checked. All 25 Playwright scenarios passed in each of four Chrome runs (100 passes). The runs used Vite development, embedded debug, the Windows release directly and the same release through NGINX over HTTPS. No failure remained in the final suites. The complete journey crosses SSR, React, HTMX, login, protected API, socket, storage, lazy feed, cache, logout and denial on Back.

The local NGINX instance used test certificates, a loopback host and temporary ports. Cloudflare-style forwarding was exercised locally. No public Tunnel, external DNS, real customer certificates, provider upload limits, public traffic, multi-region failover or non-x86 host was tested. Linux runtime verification uses the published-asset workflow after release. The pre-publication check inspects the musl ELF header and absence of an interpreter. No existing database or installed proxy was modified.
