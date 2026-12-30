# v0.1.0 verification and performance report

Measurements taken on 2026-12-30. The Windows benchmark ran the packaged executable built from code revision `9f64f3f`. The subsequent documentation commit does not change application code.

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
| `rust-axum-react-x64.exe` | 4,096,000 | 3.906 | `e2d02d09fcb45fb662b25e1dbeeb6ac70f04f0bc1c22824ea5cb134896d71ab9` |
| `rust-axum-react-x86_64` | 3,823,312 | 3.646 | `4b4e86087ab96a23608ef258460d3440f91c84a96ec0e3ab326b484ab49a947f` |

The Windows PE declares machine 0x8664. The Linux executable is ELF64, machine 62, with no interpreter segment. The benchmark copied only the Windows executable to a temporary directory and started it with an empty PATH. It timed process launch through a successful `GET /api/settings`. The response had to be a cache miss on every restart.

Seven launches took 111.457, 10.157, 10.763, 10.138, 9.921, 9.888 and 10.673 ms. **Median startup through first HTTP response was 10.157 ms.** The first launch was substantially slower. Filesystem caches and OS security scanning were not controlled.

## HTTP results

A Node HTTP client reused connections and drained each response body before issuing the next request on that worker. There were 250 warm-up requests, 2,500 samples per single-worker case and 16,000 samples at concurrency 32. Percentiles use sorted client wall times. RPS includes client overhead.

| Request | Concurrency | p50 ms | p95 ms | Requests/s |
| --- | ---: | ---: | ---: | ---: |
| `/api/products` | 1 | 0.094 | 0.158 | 9,530 |
| `/about`, full document | 1 | 0.096 | 0.166 | 9,160 |
| `/about`, HTMX fragment | 1 | 0.093 | 0.182 | 9,363 |
| Unique product pages, HTML miss | 1 | 0.098 | 0.155 | 9,397 |
| Same product page, HTML hit | 1 | 0.091 | 0.148 | 10,101 |
| `/api/settings`, JSON hit | 1 | 0.086 | 0.127 | 10,864 |
| `/api/products` | 32 | 1.633 | 2.053 | 18,708 |

The product cases checked `X-Cache` on every response. They share a warm settings value. The miss case includes a virtual lookup and rendering. With a tiny sample dataset, differences of a few microseconds are susceptible to noise. The endpoints have different payloads. Treat this as a reproducible local baseline. Database costs, TLS, NGINX, remote latency and production concurrency need their own measurements.

## Server memory

The benchmark sampled Windows `WorkingSet64` via PowerShell. All values are MiB. This is resident memory, including shared pages. Sampling does not establish a peak or measure Rust allocations directly.

- Idle after first HTTP request was **8.645 MiB**.
- The first 128 simultaneously upgraded sockets measured 11.266 MiB. The first disconnect sample measured 12.434 MiB. Across eight batches the connected samples ranged from 11.266 to 14.242 MiB. The last connected and disconnected samples were 14.047 and 12.910 MiB. Sockets were idle and then disconnected by the client. The varying working set prevents a reliable per-socket allocation estimate.
- Three successive batches made 40,000 new product requests each at concurrency 32. The samples during the batches were 14.566, 14.691 and 14.727 MiB. After 800 ms of rest they were 14.691, 14.707 and 14.730 MiB. The process did not return to cold-start memory. Post-batch samples differed by 0.039 MiB across the three batches.
- The catalogue computes only the requested numbered module. It has no array of a million records. The test required a miss on every new detail URL. Cache unit tests checked capacity on repeated success and failure. This exercises 120,000 distinct URLs without storing 120,000 pages.

## Frontend

Vite emitted 370,273 bytes in total, including 325,723 bytes of JavaScript across seven chunks. The stylesheet was 16,600 bytes raw and 4,873 bytes with the server's level-9 gzip. The WOFF2 font was 23,588 bytes and the technical SVG was 4,362 bytes. The separately embedded favicon and notices are outside these Vite totals.

Each row below used a fresh Chrome context. Sizes in bytes come from Resource Timing for JS modules only. The product row includes the visible island. Chrome's `transferSize` includes protocol overhead as reported by the browser.

| Entry | Decoded JS | Encoded JS | JS transfer |
| --- | ---: | ---: | ---: |
| `/` | 66,020 | 19,884 | 20,484 |
| `/products/example-product` | 285,135 | 87,956 | 89,456 |
| `/admin` | 258,726 | 82,147 | 83,347 |

The root requested HTMX, navigation and metadata code. React stayed out of that initial graph. The product imported React and the counter. The SPA skipped HTMX. Cold entry sizes overlap because the entries reuse chunks.

Chrome DevTools Protocol sampled the same product view after repeated trips to the list and back, following forced garbage collection.

| Round trips | Documents | DOM nodes | JS listeners | Used JS heap, bytes |
| ---: | ---: | ---: | ---: | ---: |
| 5 | 3 | 420 | 177 | 3,045,640 |
| 25 | 3 | 420 | 177 | 3,174,364 |
| 45 | 3 | 420 | 177 | 3,219,628 |

DOM and listener counts stayed stable. The measured heap rose by 173,988 bytes between the first and last samples. These short runs cannot exclude slow leaks. Repeat under a longer workload when adding persistent state, subscriptions or large data.

## Verification record

- `cargo fmt --check` and Clippy on all targets with warnings denied passed. The ordinary suite passed 15 tests, with the single opt-in PostgreSQL test run and passed separately against a temporary local PostgreSQL 19 cluster.
- All 10 Playwright scenarios passed with embedded assets, with Vite and against the Windows release executable. A clean local clone also passed all 10 with port 34827 in dev, start and packaged modes.
- `npm ci`, Oxlint, the Vite build and both Rust release targets succeeded. JavaScript and JSX are the requested source languages. The project contains no TypeScript source or type-check step.
- `npm audit` reported zero vulnerabilities. RustSec cargo-audit scanned 189 locked packages against 1,711 loaded advisories without a finding. Review of the normal Cargo graph found PostgreSQL only and no TLS backend. Some transitive versions coexist because the WebSocket and PostgreSQL stacks use different compatible dependency ranges.
- The Windows measurements do not predict Ubuntu performance. The [Ubuntu release workflow](../.github/workflows/ubuntu-release.yml) checks the published Linux executable independently.
