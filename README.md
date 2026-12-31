# rust-axum-react

A modular Rust starter for sites, APIs and WebSocket services. **Strata** is the sample UI. Axum serves pages, JSON, WebSockets and compiled assets from a single executable per platform. PostgreSQL is optional.

Public pages have real HTML before JavaScript runs. Follow ordinary links between public pages, the live demo and any React workspace without reloading the document. HTMX replaces the product outlet for catalogue links and the main region when crossing layouts. React Router handles inner workspace links. No destination is prefetched on page load, hover or focus.

## Quick start

Install stable Rust with Cargo, a native linker and Node.js 22.22 or newer with npm. Windows development uses the x64 MSVC toolchain and Visual Studio C++ Build Tools. The tested versions are in the [verification report](docs/performance.md).

```sh
git clone https://github.com/jafarmemar/rust-axum-react.git
cd rust-axum-react
npm ci
npm run dev
```

Open [127.0.0.1:3000](http://127.0.0.1:3000). Stop the process with Ctrl+C. No database, migrations or environment file are needed.

Edit [config.json](config.json) to change `port`, `workerThreads` or the commands behind the npm scripts. Axum uses the same port for development, start and both release binaries by default. `vitePort` is the separate loopback port for development assets. Restart after editing these settings. `workerThreads: 0` selects available logical CPUs. Positive integers set a capped worker count. No domain or base URL setting is required.

| Command | Result |
| --- | --- |
| `npm run dev` | Start Vite and the Rust server. Vite updates frontend assets during development |
| `cargo run --locked` | Run the Rust debug build with embedded assets |
| `npm start` | Build as needed and run the native release profile from source |
| `npm run build:frontend` | Inspect Vite output in `dist/` |
| `npm run build` | Lint, compile and copy production executables to `build/` |
| `npm run lint` | Check JavaScript and JSX with Oxlint |
| `npm test` | Run the browser suite with its own server |
| `npm run bench` | Measure a standalone build, HTTP, WebSockets and browser behavior |

Restart `npm run dev` after changing Rust or Askama templates. Vite handles frontend changes, including CSS hot updates. There is no TypeScript toolchain or React server runtime.

## Choose a server

The default build includes all examples. Set these booleans in [config.json](config.json) and restart. For a deployed binary use a sibling file. A missing key inherits the build default.

| Service | `html` | `api` | `webSockets` | `authentication` |
| --- | --- | --- | --- | --- |
| Public site with islands | true | false | false | false |
| JSON only | false | true | false | false |
| WebSockets only | false | false | true | false |
| JSON and WebSockets | false | true | true | false |
| Private API and sockets | false | true | true | true |
| Complete example | true | true | true | true |

```json
{"html":false,"api":true,"webSockets":true,"authentication":false,"port":3000}
```

With HTML off, `npm run dev` skips Vite. Build directly with `cargo build --release --locked --no-default-features` to omit frontend assets without installing Node. A source build with `html: false` also skips the asset pipeline. Rebuild with the frontend enabled to add HTML back. The two official executables can turn HTML off at runtime. Select at least one transport.

An API-only server has no HTML fallbacks. Socket-only clients send a matching HTTP Origin on upgrade. The sample private quantity receives its anonymous cookie on the upgrade when HTML is off. The signed socket needs an existing account session. Enable the API for standalone login. The React workspaces use the JSON API and are registered when both HTML and API are on. Disabling authentication removes private routes. The public workspace stays available. Omit `DATABASE_URL` for no PostgreSQL, and omit both file variables for no storage. See [authentication](docs/auth.md) and [the regression audit](docs/audit.md).

## Try the routes

| URL | Example |
| --- | --- |
| `/` and `/about` | Site metadata fallback and an Askama template override |
| `/blog/on-demand` and `/blog/fa` | A shared article template with English and Persian language and direction |
| `/blog/navigation` and `/products/module-42` | Per-record metadata titles independent of the visible heading |
| `/products` and `/products?page=2` | Persistent catalogue note, responsive images, incremental HTML and crawlable pagination |
| `/products/example-product` and `/products/module-1000000` | On-demand SSR, separate full and partial caches and a visible React island |
| `/workspace` | Public React workspace with Settings, Catalogue and Files |
| `/login` and `/profile` | Server-side session and role-aware links |
| `/ws/account` | Session and permission checked before upgrade |
| `/admin/settings` and `/account/settings` | Independent SPA roots, nested routes and JSON loading |
| `/admin/catalogue` and `/account/catalogue` | JSON batches with manual or automatic loading and retry |
| `/admin/files` and `/account/files` | Optional authenticated streaming with progress and cancellation |
| `/api/products?offset=10&limit=5` | Validated pagination |
| `/api/settings` | Cached JSON and cached source data |
| `/live` | Shared simulated price, session quantity, chart and optional echo |
| `/ws/public` and `/ws/private` | Read-only price stream and per-session quantity updates |
| `/ws` | Same-origin WebSocket echo |

Try `/live` in two tabs and a separate private window. Change the quantity in one tab. Its sibling updates immediately while the private window keeps its own quantity. All three receive the same simulated price. The demo uses an anonymous, one-hour browser session. Admin and account pages require a provisioned identity. Use the [local demo instructions](docs/auth.md#try-a-local-account) or open `/workspace` without signing in.

## Production

```sh
rustup target add x86_64-unknown-linux-musl
npm run build
```

Windows x64 builds both executables. A Linux checkout builds the Linux executable. [Download prebuilt binaries](https://github.com/jafarmemar/rust-axum-react/releases) or copy the matching output file alone.

| Platform | Executable |
| --- | --- |
| Windows x64 | `build/rust-axum-react-x64.exe` |
| Linux x86_64 for Intel or AMD (musl) | `build/rust-axum-react-x86_64` |

```powershell
.\build\rust-axum-react-x64.exe
# Override for this run
.\build\rust-axum-react-x64.exe -p 8080
```

```sh
chmod +x build/rust-axum-react-x86_64
./build/rust-axum-react-x86_64
# Override for this run
./build/rust-axum-react-x86_64 --port 8080
```

Run one command at a time. Both executables accept `-p 8080`, `--port 8080` and `--port=8080`. The binary reads `config.json` beside itself or at the repository root for a packaged `build/` path. For example, `{"port":8080,"workerThreads":2}` uses two workers when available. Port flags override the port and keep the worker setting. A standalone binary defaults to the embedded port (3000 here) and automatic workers.

The default is loopback HTTP. Use [local NGINX or Cloudflare Tunnel](docs/deployment.md#reverse-proxy-contract) for public traffic. No Node, npm, Vite, template directory, static directory or configuration file is needed at runtime. See [build and deployment](docs/deployment.md) for the proxy contract, build inputs and release checks.

## Store files outside the executable

Set `FILE_ROOT` to an existing dedicated absolute directory such as `/srv/strata/files` or `D:\StrataData\files` and supply a random `FILE_TOKEN` through the server environment. Restart, open `/workspace/files` and enter the token. Both uploads and downloads use that directory across deployments. With both variables absent the transfer API is disabled. See [file transfers](docs/transfers.md) for permissions, cURL, quotas, resume and NGINX.

## Optional database and testing

Set `DATABASE_URL` in the process environment for local PostgreSQL. SQLx establishes a bounded pool and fails startup if the configured connection fails. The public example reads one setting without application tables. For database-backed sign-in first apply [the auth schema](src/framework/database/auth.sql). The current build has no PostgreSQL TLS transport. See [data and caching](docs/data.md) for settings, transactions and safe invalidation.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
npm run lint
npx playwright install chromium
npm test
```

Run `node scripts/test-postgres.mjs` for the separate real PostgreSQL test if `initdb` and `pg_ctl` are installed. See [testing](docs/testing.md) for running with local Chrome, Vite or a production binary.

## Structure and guides

| Path | Responsibility |
| --- | --- |
| `src/main.rs`, `src/lib.rs` | Startup, router composition, limits and graceful shutdown |
| `src/framework/` | Reusable HTTP, rendering, cache, storage and authentication infrastructure |
| `src/framework/database/` | Shared SQLx pool setup and optional authentication schema |
| `src/app/pages/`, `src/app/api.rs` | Blog, products, workspaces and public JSON |
| `src/app/access/`, `src/app/websocket/` | Sign-in forms, account and admin APIs, live session state |
| `templates/` | Layouts, components, pages grouped by route family and shared error views |
| `frontend/` | Browser helpers in `lib/`, React views in `apps/pages/`, reusable components, islands and Tailwind |
| `scripts/`, `build.rs` | Commands, Vite integration, packaging and measurements |
| `tests/` | Rust integration and Playwright coverage |

Start with [architecture and routing](docs/architecture.md), then [pages, metadata and interactivity](docs/rendering.md). Read [security and deployment](docs/deployment.md), [measurements](docs/performance.md) and [AGENTS.md](AGENTS.md) before adapting the project. Rust and npm versions are locked by `Cargo.lock` and `package-lock.json`. Browser library and font notices ship at `/frontend-notices.txt`.
