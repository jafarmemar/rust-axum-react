# Testing guide

Start from `npm ci` in the repository root. Tests use the same frontend build path as the executable. Stop any running application on the configured port before launching Playwright or the benchmark. Leave `DATABASE_URL` and `DEMO_WRITES` unset for the ordinary browser suite.

## Rust

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

| Location | Coverage |
| --- | --- |
| `src/framework/config.rs` | Worker selection and clamping, invalid configuration, port flags and unexpected arguments |
| `src/framework/cache.rs` | Hits, misses, key, group and namespace isolation, clearing, bounded capacity, bypass, failed and cancelled loads, 64 concurrent callers, invalidation while loading |
| `src/framework/head.rs` | Site, template and page precedence with independent language, direction, robots and Open Graph fields |
| `tests/modes.rs` | Actual API-only, WebSocket-only and combined processes without HTML, Node, authentication or PostgreSQL. Repeat with `cargo test --locked --no-default-features --test modes` |
| `tests/http.rs` | Startup combinations, loopback and remote headers, Tower requests, HTML variants, redirects, missing URLs, canonical origins, cache variation, SPA boundaries, JSON validation, body limits, scoped mutation, escaping, asset types, gzip and 304 responses |
| `tests/transfers.rs` | Credentials, origin, private IDs, quota, cancellation cleanup, timeout, malformed batches, HEAD, If-Range, 206, 416 and deletion |
| `tests/websocket.rs` | Real listener, origin and cookie rejection, public fan-out, private session isolation, invalid commands, echo, close acknowledgement, oversized messages and shutdown |
| `tests/database.rs` | Startup without a URL, configured connection failure without secret disclosure and opt-in real database checks |

## PostgreSQL

When the PostgreSQL utilities are on PATH, run the isolated test as an ordinary OS user with permission to initialize a local cluster.

```sh
node scripts/test-postgres.mjs
```

The script selects an available loopback port, creates a temporary cluster under `target/` with a random password, runs both ignored tests, stops the temporary instance and removes its data. It does not use or modify an installed PostgreSQL service. The test checks a bounded SQLx pool, concurrent parameterized reads, transaction commit and rollback, statement timeout configuration, data cache reuse and the error path after pool closure.

The second test installs [auth.sql](../src/framework/database/auth.sql) in this temporary cluster, exercises real logins, role and permission edits, notifications and revocation. Set `TEST_QUERY_COUNTS=1` before launching the script if pg_stat_statements is installed. On an existing test database only run `cargo test --locked --test database postgres_pool_concurrent_queries_and_transactions -- --ignored` with `TEST_DATABASE_URL` set. Do not set `TEST_AUTH_SCHEMA` on an existing database.

## Browser

```sh
npm run lint
npx playwright install chromium
npm test
```

With Chrome already installed, set `BROWSER_CHANNEL=chrome` in the shell to use it instead. Playwright starts `cargo run --locked` by default. It runs one worker to keep navigation and timing checks predictable. For Windows testing on the same suite, use the following commands in PowerShell.

```powershell
$env:BROWSER_CHANNEL = 'chrome'
$env:TEST_SERVER = 'npm run dev'
npm test
$env:TEST_SERVER = 'build\rust-axum-react-x64.exe'
npm test
Remove-Item Env:TEST_SERVER
```

Use the full default configuration for the browser suite. The fixture generates random ephemeral accounts and a private store under `target/`. To exercise a local HTTPS reverse proxy use the [NGINX example](nginx.conf) with a localhost certificate, a spare loopback TLS port and the normal backend port. Set `TEST_PROXY_PORT` to the TLS port. Only this test mode permits the local self-signed certificate. The [journey tests](../tests/browser/auth.spec.js) cover HTMX, React, native forms, rotation, CSRF, ownership, real socket closure, uploads, downloads, lazy loading, logout and denied history restoration.

The suite counts full document requests while moving from a Persian article to both workspaces and back. It exercises Back, Forward, multi-entry history jumps, deep links, refresh, failed requests, delayed imports, keyboard activation, native API clicks and links that must bypass HTMX. It checks that hovering or focusing a workspace link makes no destination requests. Other checks cover metadata inheritance, independent titles for slugs, obsolete tags, RTL, LTR, browser-default attributes and public pages without JavaScript.

The live tests open two tabs in one browser context and a third tab in an independent context. They compare live prices, mutate each session separately, reload and verify socket shutdown on navigation. Vite's own development connection is excluded. An intentionally intercepted HTTP 503 in the failure scenario may appear in the Vite log. Traces from failures stay under the ignored `test-results/` directory.

The feature suite checks outlet identity, note state, metadata, history and scroll restoration, real 404 swaps, reserved image dimensions, responsive source selection, near-viewport requests, bounded HTML and JSON groups, retry, abort and native pagination with scripts disabled.

## File transfers and workers

After packaging run `node scripts/bench-files.mjs 256 2048` with at least 5 GiB free under `target/`. The script starts a private instance with random credentials and a separate temporary directory. It streams generated data, verifies SHA-256 after full and resumed downloads, checks cancellation, cleanup, four occupied permits and an overload response, then deletes the test data. API and HTML probes run in a separate Node worker during simultaneous upload and download. Windows reports process CPU seconds and peak working set. `FILE_BUFFER_KIB` selects a buffer for comparisons.

To verify a deployed binary, start with the executable alone in a new directory. Check automatic sizing and the embedded port. Add a sibling `config.json` with `{"workerThreads":2}`. Restart using `-p 8080` and check the clamped active count. Try 0, 1, 3, 4 and a count above capacity. Check the warning, then verify that negative, fractional, null and nonnumeric settings reject startup even with a port flag. For the main benchmark, `BENCH_WORKERS=4` writes a temporary sibling file to isolate the worker count. `BENCH_BIN` selects another packaged executable.

## Review and release

- Run `npm audit`, `cargo tree --locked -e normal` and `cargo audit` with RustSec's cargo-audit installed. Confirm that only the PostgreSQL driver is compiled.
- Run `npm run build:frontend` to inspect chunk boundaries. Confirm the plain SSR entry has no eager React import and the React Router chunk stays in the workspaces.
- Run `node scripts/bench-auth.mjs` after packaging to measure public traffic with authentication off and on, login cost and protected requests on a temporary process.
- Run `npm run build` then `npm run bench`. The benchmark makes real requests to a temporary copy of the binary. It also checks three shared prices across 128 simultaneous Chrome WebSockets. The [report](performance.md) describes the workload and caveats.
- For a port change, edit `config.json` in a clean checkout, then rerun the suite with `TEST_SERVER` set to `npm run dev`, `npm start` and the newly packaged executable. The Playwright base address follows the configured port.
- The [release workflow](../.github/workflows/ubuntu-release.yml) verifies the actual Linux download. Check the workflow result and asset hashes for each tag.
