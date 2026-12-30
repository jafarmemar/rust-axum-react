# v1.0.0 verification and performance report

Measurements taken on 2026-12-30. The Windows benchmark ran the packaged executable built from code revision `4e7a9cf` with the benchmark from `dbc51d1`.

## Environment

| Item | Tested version or condition |
| --- | --- |
| Host | Windows 11 Enterprise 10.0.26300, Intel Core i7-11800H, 16 logical CPUs, 31.7 GiB visible RAM |
| Toolchain | Rust and Cargo 1.100.1, x86_64-pc-windows-msvc, Node 26.11.1, npm 11.20.0 |
| Server | Axum 0.8.9, Tokio 1.55.1, Tower 0.5.3, Tower HTTP 0.7.1, Askama 0.16.1 |
| Data and logs | SQLx 0.9.1, Serde 1.0.230, serde_json 1.0.157, tracing 0.1.45, tracing-subscriber 0.3.24 |
| Frontend | React and React DOM 19.3.1, React Router 8.5.5, HTMX 2.0.11, Tailwind CSS 4.3.5, Vite 8.4.6 |
| Verification | Playwright 1.66.1, Chrome 159.0.8154.113, Oxlint 1.100.0, PostgreSQL 19 for the isolated integration test |
| Profile | Cargo release, optimization level 3, thin LTO, one codegen unit, stripped symbols, four Tokio workers |
| Transport | Loopback HTTP/1.1 on one machine, no proxy, TLS or database in the benchmark |

Reproduce with `npm ci`, `rustup target add x86_64-unknown-linux-musl`, `npm run build` and `npm run bench`. Set `BROWSER_CHANNEL=chrome` to use installed Chrome or install Playwright Chromium. The [benchmark source](../scripts/bench.mjs) prints raw results. Close other servers on the configured port first.

## Binaries and startup

| File | Bytes | MiB | SHA-256 |
| --- | ---: | ---: | --- |
| `rust-axum-react-x64.exe` | 4,172,800 | 3.979 | `0c2fee808d372c317404a94193f389e4b753afc7d53e59cc13b17140cb7f4e82` |
| `rust-axum-react-x86_64` | 3,885,712 | 3.706 | `545f54e80495b7f37c62cbd51d08a31b32f86f870dbddf2bc559761ecbeccdee` |

The Windows PE declares machine 0x8664. The Linux executable is ELF64, machine 62, with no interpreter segment. The benchmark copied only the Windows executable to a temporary directory, started it with an empty PATH and timed process launch through a successful `GET /api/settings`. The response had to be a cache miss on every restart.

Seven launches took 113.895, 10.418, 9.958, 9.642, 9.563, 9.425 and 9.698 ms. **Median startup through first HTTP response was 9.698 ms.** The first launch was substantially slower. Filesystem caches and OS security scanning were uncontrolled.

## HTTP results

A Node HTTP client reused connections and drained each response body before issuing the next request on that worker. After eight batches of WebSocket connections there were 250 warm-up requests, 2,500 samples per single-worker case and 16,000 samples at concurrency 32. Percentiles use sorted client wall times. RPS includes client overhead.

| Request | Concurrency | p50 ms | p95 ms | Requests/s |
| --- | ---: | ---: | ---: | ---: |
| `/api/products` | 1 | 0.150 | 0.385 | 5,109 |
| `/about`, full document | 1 | 0.133 | 0.360 | 5,550 |
| `/about`, HTMX fragment | 1 | 0.138 | 0.387 | 4,944 |
| Unique product pages, HTML miss | 1 | 0.138 | 0.377 | 5,187 |
| Same product page, HTML hit | 1 | 0.128 | 0.343 | 5,818 |
| `/api/settings`, JSON hit | 1 | 0.120 | 0.294 | 7,121 |
| `/api/products` | 32 | 2.673 | 6.023 | 10,252 |

The product cases checked `X-Cache` on every response. They share a warm settings value. The miss case includes a virtual lookup and rendering. With tiny payloads, response generation accounts for only part of the end-to-end time.

### Comparison with the previous build

Results varied considerably with the workload. Repeating the server test with the previous Windows executable after eight socket batches gave 9,517 requests/s for concurrent JSON. An additional HTTP-only comparison used six fresh launches in the order old, new, new, old, old, new. The same client measured the first three endpoints and the concurrent case above. These are medians of the three runs per version.

| Request | Previous build, requests/s | v1.0.0, requests/s |
| --- | ---: | ---: |
| JSON | 11,455 | 11,102 |
| Full document | 10,264 | 9,784 |
| Fragment | 10,076 | 10,517 |
| Concurrent JSON | 17,959 | 17,859 |

Small differences between these runs are within the observed variation. Measure production workloads with the actual proxy, network, concurrency and database.

## WebSockets and server memory

- After the first HTTP request, Windows `WorkingSet64` was **8.746 MiB**. This measures resident memory including shared pages. Sampled values cannot establish a peak or measure Rust allocations directly.
- Eight batches of 128 idle echo sockets measured 11.469–14.656 MiB while connected. The last connected and disconnected samples were 14.492 and 12.746 MiB. The varying working set prevents a reliable per-socket allocation estimate.
- Three successive batches made 40,000 new product requests each at concurrency 32. The samples during each batch were 14.848, 15.004 and 15.004 MiB. After 800 ms of rest they were 15.004, 15.004 and 15.051 MiB. The benchmark required a miss for every new product URL. The catalogue computes only the requested numbered module.
- A separate Chrome test opened **128 simultaneous public sockets**. After the initial snapshot every subscriber received three common prices. Elapsed times between the first and last JS callbacks for each price were 6.8, 3.7 and 7.7 ms. This measures delivery spread within one local browser, including its event loop. Clients on different networks may observe different delays or skip intermediate values under backpressure.

## Frontend

Vite emitted 377,224 bytes including 330,183 bytes of JavaScript across seven chunks. The stylesheet was 19,091 bytes raw and 5,342 bytes with level-9 gzip. The WOFF2 font was 23,588 bytes and the technical SVG was 4,362 bytes. The separately embedded favicon and notices are outside these Vite totals.

Each row used a fresh Chrome context. Sizes in bytes come from Resource Timing for JS modules only. The product row includes the visible island. Chrome's `transferSize` includes protocol overhead as reported by the browser.

| Entry | Decoded JS | Encoded JS | JS transfer |
| --- | ---: | ---: | ---: |
| `/` | 67,581 | 20,139 | 20,439 |
| `/products/example-product` | 286,736 | 88,213 | 89,413 |
| `/admin` | 325,765 | 101,983 | 103,183 |

The public entry grew by 255 encoded bytes from the previous build. It still loads one script without React. Direct workspace entry now includes shared navigation so that a user can leave for a public page without a full reload. This increases cold workspace JS by 19,836 encoded bytes. The browser reuses those modules across views. No links trigger destination fetches on hover or focus.

Chrome DevTools Protocol sampled the same product view after repeated trips to the list and back, following forced garbage collection.

| Round trips | Documents | DOM nodes | JS listeners | Used JS heap, bytes |
| ---: | ---: | ---: | ---: | ---: |
| 5 | 3 | 430 | 175 | 2,786,364 |
| 25 | 3 | 430 | 175 | 2,921,960 |
| 45 | 3 | 430 | 175 | 2,944,404 |

DOM and listener counts stayed stable. The measured heap rose by 158,040 bytes between the first and last samples. These short runs cannot exclude slow leaks.

## Verification record

- `cargo fmt --check` and Clippy on all targets with warnings denied passed. The ordinary suite passed 18 tests. The opt-in database test also passed with a temporary local PostgreSQL 19 cluster.
- All 16 Playwright scenarios passed with embedded debug assets, Vite and the Windows release executable. Browser coverage includes single-document navigation, destination loading, native transport links, session isolation and socket cleanup.
- A clean checkout passed `npm ci`, Oxlint and the Vite build. All ten asset hashes matched. Both Rust release targets compiled. Windows tests verified standalone operation, flag precedence, invalid input, sibling and project configuration, and the embedded port.
- `npm audit` reported zero vulnerabilities. RustSec cargo-audit scanned 189 locked packages against 1,712 advisories without a finding. The direct `getrandom` dependency uses the version already present through SQLx and provides operating-system randomness for demo session identifiers.
- The [Ubuntu release workflow](../.github/workflows/ubuntu-release.yml) verifies the published Linux executable independently. All performance numbers above come from Windows.
