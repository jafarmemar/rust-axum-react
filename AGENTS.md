# Working on rust-axum-react

## Architecture

Keep one Rust crate. `src/lib.rs` composes Axum routers and middleware. `src/framework/` holds reusable infrastructure. `src/app/` owns route decisions and domain behavior. Keep the example small enough to copy into a new project. Use `src/app/access/` for private forms, session APIs and admin methods. Keep the SQLx connection and auth schema in `src/framework/database/`.

Start with these guides when changing the corresponding boundary.

- [Routing and services](docs/architecture.md) and [access control](docs/auth.md)
- [Askama, metadata, HTMX and React](docs/rendering.md)
- [SQLx and caching](docs/data.md)
- [Streaming transfers](docs/transfers.md)
- [Security and deployment](docs/deployment.md)
- [Testing](docs/testing.md) and [benchmarks](docs/performance.md)

## Choose the smallest rendering boundary

- Use SSR for indexable content. Register GET handlers in `src/app/pages.rs` or a route family under `src/app/pages/`, derive `Template` on its Rust view model and implement `PageTemplate`. Call `view.page` with `Meta`. Fetch one record per detail page or a bounded list.
- Place shared markup in `templates/components/`. Preserve automatic HTML escaping. The layout's `content|safe` accepts only an already typed Askama template. Never pass raw database values through `safe`.
- Global defaults live in `App::configured`. A template's `HEAD` overrides individual fields. A request's `Meta.head` has final priority. Preserve omitted `lang` and `dir`. Test metadata on direct requests, swaps and restoration.
- Keep SSR anchors usable without JavaScript. Keep the persistent header outside `#content`. Use ordinary anchors for links between HTML views and React Router links within a workspace. Preserve click-only HTMX navigation, history, response variants and head synchronization. Leave API, WebSocket transports, downloads and external links to the browser. Avoid preloading destinations.
- Extend the Askama root and site blocks for shared families. Vary full, main, outlet and batch responses independently. Keep real paginated anchors, image dimensions and native lazy loading. Disconnect observers and cancel requests on removal. Return real error statuses through the shared policy.
- Use an island for a small interactive region. Register a literal dynamic import in `frontend/islands/index.js`, validate props and return the `createRoot` root. Use `hx-disable` and `hx-history="false"` on the host. Cancel observers, effects, fetches and sockets when removed. Do not hydrate Askama HTML.
- Use a new `workspace` registration only for a client-owned route family. Match the server deep-link allowlist with the nested routes in `frontend/apps/main.jsx`. Keep `/api`, `/ws` and `/assets` outside SPA fallbacks. Test direct deep links and reload.
- Write JavaScript and JSX. Use Tailwind utilities and the shared theme. Keep complete utility names in the scanned sources. Avoid extra bundles for plain HTML.

## Optional services

- Keep `html`, `api`, `webSockets` and `authentication` independent. Register routes once at startup. Disabled private routes must disappear. Never turn a private endpoint into a public fallback. Keep API-only and socket-only builds free of Vite startup and HTML errors. Run `cargo test --locked --no-default-features --test modes`.
- Apply `app::access::protect` once per private group. Check method permissions and ownership on the extracted identity. Keep browser writes behind Origin and CSRF. Validate signed socket sessions before upgrade and disconnect on expiry or invalidation. Keep shared caches public.
- Accept forwarded headers only over loopback. Keep domain names and certificates at the edge. Recheck direct HTTP and HTTPS proxy paths when changing headers.

## Data and transports

- Add public JSON endpoints under `app/api.rs`. Keep signed endpoints in `app/access/api.rs` or `app/access/admin.rs`. Use typed extractors, reject unexpected input and return appropriate statuses. Keep validation errors consistent. Group protected routes behind an authorization layer before exposing any privileged data.
- Share domain behavior in services. Avoid making internal HTTP requests from SSR. Keep parameterized PostgreSQL queries in the repository. Use the existing pool, explicit projections, bounded queries and transactions. Keep the no-database path working. Never query a database during builds.
- Caching is opt-in. Prefer small keys and cheap clones of `Bytes` or `Arc`. Include every public variant and maintain finite capacity. Keep full HTML and fragments separate. Bypass shared caches for user-specific responses.
- After successful mutation or commit, invalidate source data first and then all derived outputs. Include tests for failed mutations, concurrent loaders, cancellation and invalidation during a load. Keep locks outside async work.
- Keep the optional file router behind authorization and its own limits. Use a private absolute `FILE_ROOT` with a single writer. Stream bodies and fields, count received bytes, bound disk reservations, roll back incomplete files and preserve range and challenge headers. Never embed uploads or cache file bodies.
- Add WebSocket endpoints using native Axum upgrades. Check origin, enforce finite permits, bound buffers and payloads, and handle backpressure and shutdown. Avoid detached loops and unbounded queues.
- Load only what the request needs. Avoid startup scans, static generation of data pages, large deep copies, periodic cache sweeps and polling. Compare release measurements for changes affecting throughput or memory.

## Build, security and verification

- `config.json` is trusted build input. Keep the application port consistent and preserve runtime `-p` and `--port` overrides. Runtime JSON accepts an IP host, port, `workerThreads` and feature switches. Read it before creating Tokio even with a port flag. Missing workers or zero mean automatic. Do not add a required public URL or a TLS listener. Preserve loopback binding and proxy header validation. Keep credentials in process environment variables.
- Keep headers, CSP, body limits, request timeouts, origin checks and generic client errors intact. Avoid logging tokens, query strings, payloads, raw SQL errors and connection strings. The demo mutation is opt-in and local.
- Prefer existing standard APIs. Justify new dependencies and features against runtime cost and maintenance. Review lockfile changes and run dependency audits. Commit both lockfiles. Do not commit generated assets, binaries, environment files or credentials.
- Run `npm ci` on clean checkouts. Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `npm run lint` and `npm test`. Use the isolated PostgreSQL test when changing data access.
- For release work, run `npm run build` on Windows x64 with the Linux musl target installed. Validate both named outputs. Run `node scripts/bench-files.mjs 256 2048` for transfer changes when sufficient disk is available. Keep frontend compilation inside the Cargo build path. Production must run with a single native executable and no Node runtime.
- Keep docs and examples synchronized with code. State what was tested and which external checks remain. Publishing or deploying a change requires an explicit request.
