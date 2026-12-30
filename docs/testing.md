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
| `src/framework/cache.rs` | Hits, misses, key, group and namespace isolation, clearing, bounded capacity, bypass, failed and cancelled loads, 64 concurrent callers, invalidation while loading |
| `src/framework/head.rs` | Site, template and page precedence with independent language, direction, robots and Open Graph fields |
| `tests/http.rs` | Tower requests, HTML variants, redirects, missing URLs, canonical origins, cache variation, SPA boundaries, JSON validation, body limits, scoped mutation, escaping, asset types, gzip and 304 responses |
| `tests/websocket.rs` | Native TCP listener, origin rejection, text and binary echoes, peer close acknowledgement, oversized messages and graceful shutdown |
| `tests/database.rs` | Startup without a URL, configured connection failure without secret disclosure and opt-in real database checks |

## PostgreSQL

When the PostgreSQL utilities are on PATH, run the isolated test as an ordinary OS user with permission to initialize a local cluster.

```sh
node scripts/test-postgres.mjs
```

The script selects an available loopback port, creates a temporary cluster under `target/` with a random password, runs the ignored test, stops the temporary instance and removes its data. It does not use or modify an installed PostgreSQL service. The test checks a bounded SQLx pool, concurrent parameterized reads, transaction commit and rollback, statement timeout configuration, data cache reuse and the error path after pool closure.

Alternatively set `TEST_DATABASE_URL` to an existing test database and run `cargo test --locked --test database -- --ignored`. The test needs no business tables.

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

The suite verifies content without JavaScript, an ordinary fragment swap, persistent layout, Back, Forward, refresh, navigation errors and loading states. It checks metadata inheritance, removal of old tags, RTL, LTR and browser-default attributes. Island tests cover delayed imports, repeated initialization, counter changes and socket closure when leaving a page. Both SPA families have direct link, refresh and router history checks. An intentionally intercepted HTTP 503 in the failure scenario may appear in the Vite log. Traces from failures stay under the ignored `test-results/` directory.

## Review and release

- Run `npm audit`, `cargo tree --locked -e normal` and `cargo audit` with RustSec's cargo-audit installed. Confirm that only the PostgreSQL driver is compiled.
- Run `npm run build:frontend` to inspect chunk boundaries. Confirm the plain SSR entry has no eager React import and the React Router chunk stays in the workspaces.
- Run `npm run build` then `npm run bench`. The benchmark makes real requests to a temporary copy of the binary. The [report](performance.md) describes the workload and caveats.
- For a port change, edit `config.json` in a clean checkout, then rerun the suite with `TEST_SERVER` set to `npm run dev`, `npm start` and the newly packaged executable. The Playwright base address follows the configured port.
- The [release workflow](../.github/workflows/ubuntu-release.yml) verifies the actual Linux download. Check the workflow result and asset hashes for each tag.
