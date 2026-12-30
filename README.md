# rust-axum-react

A small Rust reference application for building HTML-first sites. **Strata** is the sample UI. Axum serves pages, JSON, WebSockets and compiled assets from a single executable per platform. PostgreSQL is optional.

Public pages have real HTML before JavaScript runs. HTMX replaces the main region on internal navigation. Only pages with interactive islands import React. Two separate URL families demonstrate React Router and direct deep links.

## Quick start

Install stable Rust with Cargo, a native linker and Node.js 22.22 or newer with npm. Windows development uses the x64 MSVC toolchain and Visual Studio C++ Build Tools. The tested versions are in the [verification report](docs/performance.md).

```sh
git clone https://github.com/jafarmemar/rust-axum-react.git
cd rust-axum-react
npm ci
npm run dev
```

Open [127.0.0.1:3000](http://127.0.0.1:3000). Stop the process with Ctrl+C. No database, migrations or environment file are needed.

Edit [config.json](config.json) to change `port` or the commands behind the npm scripts. Axum uses the same port for development, start and both release binaries. `vitePort` is the separate loopback port for development assets. Restart development or rebuild after editing the port. No domain or base URL setting is required.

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

## Try the routes

| URL | Example |
| --- | --- |
| `/` and `/about` | Site metadata fallback and an Askama template override |
| `/blog/on-demand` and `/blog/fa` | A shared article template with English and Persian language and direction |
| `/products` | A bounded sample from a virtual catalogue |
| `/products/example-product` and `/products/module-1000000` | On-demand SSR, separate full and partial caches and a visible React island |
| `/admin/settings` and `/account/settings` | Independent SPA roots, nested routes and JSON loading |
| `/api/products?offset=10&limit=5` | Validated pagination |
| `/api/settings` | Cached JSON and cached source data |
| `/live` and `/ws` | Browser demo and same-origin WebSocket echo |

These are public examples. The admin path has no authentication. Do not place private operations behind it without adding authorization.

## Production

```sh
rustup target add x86_64-unknown-linux-musl
npm run build
```

Windows x64 builds both executables. A Linux checkout builds the Linux executable. [Download prebuilt binaries](https://github.com/jafarmemar/rust-axum-react/releases) or copy the matching output file alone.

| Platform | Executable |
| --- | --- |
| Windows x64 | `build/rust-axum-react-x64.exe` |
| Ubuntu x86_64 for Intel or AMD | `build/rust-axum-react-x86_64` |

```powershell
.\build\rust-axum-react-x64.exe
```

```sh
chmod +x build/rust-axum-react-x86_64
./build/rust-axum-react-x86_64
```

Both listen on loopback HTTP. Put a local NGINX instance in front for public hosting and TLS. No Node, npm, Vite, template directory, static directory or configuration file is needed at runtime. See [build and deployment](docs/deployment.md) for the proxy contract, build inputs and release checks.

## Optional database and testing

Set `DATABASE_URL` in the process environment for local PostgreSQL. SQLx establishes a bounded pool and fails startup if the configured connection fails. The sample reads one public setting without application tables. The current build has no PostgreSQL TLS transport. See [data and caching](docs/data.md) for settings, transactions and safe invalidation.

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
| `src/framework/` | Generic rendering, head resolution, HTTP policy, assets, cache and SQLx setup |
| `src/app/` | Route handlers, examples, services, repositories and socket sessions |
| `templates/` | Shared layouts, HTML components and page bodies |
| `frontend/` | JavaScript, JSX, islands, workspaces, Tailwind CSS and local artwork |
| `scripts/`, `build.rs` | Commands, Vite integration, packaging and measurements |
| `tests/` | Rust integration and Playwright coverage |

Start with [architecture and routing](docs/architecture.md), then [pages, metadata and interactivity](docs/rendering.md). Read [security and deployment](docs/deployment.md), [measurements](docs/performance.md) and [AGENTS.md](AGENTS.md) before adapting the project. Rust and npm versions are locked by `Cargo.lock` and `package-lock.json`. Browser library and font notices ship at `/frontend-notices.txt`.
