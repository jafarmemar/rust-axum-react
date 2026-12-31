# v1.0.0 verification and performance report

Windows loopback measurements on 2026-12-31 compare the published executable at `8200cf1`, a local build with the new features immediately before the directory changes, and the final package. All use version 1.0.0. Git history and hashes identify the builds.

## Environment

| Item | Tested version or condition |
| --- | --- |
| Host | Windows 11 Enterprise 10.0.26300, Intel Core i7-11800H, 16 logical CPUs, 31.7 GiB visible RAM |
| Toolchain | Rust and Cargo 1.100.1, x86_64-pc-windows-msvc, Node 26.11.1, npm 11.20.0 |
| Server | Axum 0.8.9, Tokio 1.55.1, Tower 0.5.3, Tower HTTP 0.7.1, Askama 0.16.1 |
| Data and logs | SQLx 0.9.1, Serde 1.0.230, serde_json 1.0.157, tracing 0.1.45, tracing-subscriber 0.3.24 |
| Frontend | React and React DOM 19.3.1, React Router 8.5.5, HTMX 2.0.11, Tailwind CSS 4.3.5, Vite 8.4.6 |
| Verification | Playwright 1.66.1, Chrome 159.0.8154.113, Oxlint 1.100.0, PostgreSQL 19 for the isolated integration test |
| Profile | Cargo release, optimization level 3, thin LTO, one codegen unit, stripped symbols, 4 workers for comparisons and automatic (16) for the standard run |
| Transport | Loopback HTTP/1.1 on one machine, no proxy, TLS or database in the benchmark |

Reproduce with `npm ci`, `rustup target add x86_64-unknown-linux-musl`, `npm run build` and `npm run bench`. Set `BROWSER_CHANNEL=chrome` to use installed Chrome or install Playwright Chromium. The [benchmark source](../scripts/bench.mjs) prints raw results. Close other servers on the configured port first.

## Packages

| Executable | Published bytes | Before reorganization | Final bytes | Final SHA-256 |
| --- | ---: | ---: | ---: | --- |
| `rust-axum-react-x64.exe` | 4,807,680 | 6,038,016 | 6,027,776 | `109762664f22f5edd89b897dbe47e0e682c649557b1673ccbc2bad17764736cc` |
| `rust-axum-react-x86_64` | 4,326,576 | 5,274,224 | 5,269,328 | `192f76c25590bf894499c2ec2b170c4ef636f3130a0e91564762f7c39389d00b` |

The Windows PE targets x64 (0x8664). The Linux musl artifact is ELF64, machine 62, with no interpreter segment. The full packages include the authentication service, password verifier, role management, forms and additional views. Moving and consolidating code shaved 10,240 and 4,896 bytes respectively from the feature-complete builds. A separate Windows `--no-default-features` check produced a 5,128,192-byte executable without the HTML and asset bundle. It is not a third release file.

The published Windows SHA-256 was `6eeaad815e756d81db0487b7717503d0cb79767632745fff88c4db2fa0bcfcf4`. The pre-reorganization Windows build was `e5e630bf8156d6e48b0ea298056310e0f4c54fb9f8dd4838902c02d16ac8d0ff`.

## HTTP and process cost

Set `BENCH_BIN` to select an executable, `BENCH_WORKERS=4` for the matched comparison and `BENCH_HTTP_ONLY=1` to omit the browser phase. Each column in the four-worker comparison is the median of three runs. Order rotated across runs to reduce time bias. The last column comes from one normal `npm run bench` run with all 16 logical CPUs. Its latency columns are in milliseconds. Each sequential route had 2,500 keep-alive requests. Concurrent JSON had 16,000 across 32 connections. The client verified hits and misses.

| Workload | Published req/s | Before move req/s | Final req/s | Auto req/s | Auto p50 / p95 / p99 |
| --- | ---: | ---: | ---: | ---: | --- |
| JSON products | 5,994 | 5,530 | 6,531 | 5,229 | 0.172 / 0.313 / 0.426 |
| SSR about | 5,923 | 5,779 | 7,501 | 5,917 | 0.161 / 0.272 / 0.399 |
| About fragment | 6,907 | 5,515 | 8,228 | 7,480 | 0.110 / 0.207 / 0.345 |
| Product HTML miss | 5,968 | 5,598 | 6,958 | 4,129 | 0.224 / 0.412 / 0.610 |
| Product HTML hit | 4,867 | 4,907 | 7,459 | 5,470 | 0.166 / 0.305 / 0.472 |
| Settings JSON hit | 7,782 | 6,690 | 9,034 | 6,793 | 0.139 / 0.218 / 0.355 |
| Concurrent JSON | 14,604 | 14,617 | 15,141 | 13,985 | 2.009 / 3.787 / 5.074 |

| Process metric | Published | Before move | Final | Auto |
| --- | ---: | ---: | ---: | ---: |
| Startup median, ms | 13.070 | 12.867 | 12.419 | 12.616 |
| Working set after first response, MiB | 8.805 | 9.020 | 9.020 | 9.336 |
| Working set after 120,000 distinct products, MiB | 13.273 | 13.309 | 13.172 | 18.199 |
| Peak working set, MiB | 14.039 | 13.336 | 13.207 | 18.473 |
| CPU seconds | 8.594 | 7.969 | 8.094 | 8.313 |

Startup measures launch through the first successful `/api/settings` cache miss across seven starts per run. Each executable ran from a temporary directory with an empty PATH. Memory and CPU describe the server process through eight connect/disconnect passes of 128 WebSockets, HTTP measurements and three passes of 40,000 distinct product cache misses. The browser, client, OS cache and antivirus are outside the process figures.

At four workers, concurrent JSON medians rose from 14,617 before the move to 15,141 req/s. Individual final runs ranged from 14,011 to 18,770. CPU time rose from 7.969 to 8.094 seconds relative to the pre-move build (1.6%) and fell relative to the published package. The idle footprint was unchanged by the move and about 0.22 MiB higher than the published package. These samples show no consistent throughput loss from the directory changes. The spread is too large to attribute a speedup to the refactor. The automatic setting had a higher working set on this machine. Measure both settings with the target workload before choosing a worker cap.

## Authentication and query cost

`node scripts/bench-auth.mjs` runs the same public route with the authentication group off, on, on and off on four workers. Each pass warms up 16 connections with 1,600 requests before timing 16,000. HTML and WebSockets are disabled. The login workload includes obtaining a challenge and validating the password. Signed reads use an existing session. Set `BENCH_BIN` to repeat with the backend-only executable.

| Binary | Public off req/s | Public on req/s | Login p50 ms | Signed read p50 ms, sequential | Signed read req/s, 16 connections |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full | 10,974 / 13,705 | 12,819 / 12,514 | 17.299 / 16.724 | 0.142 / 0.134 | 11,831 / 13,236 |
| Backend only | 10,655 / 13,138 | 12,769 / 11,925 | 16.741 / 16.665 | 0.141 / 0.120 | 11,609 / 12,662 |

The public results with authentication enabled fall inside the range recorded with it disabled. This client-side measurement cannot resolve a small middleware cost. Each enabled pass measured ten logins, 1,000 sequential identity reads and 2,400 concurrent reads. The full executable peaked at 29.535 MiB with password verification and ended those passes at 10.535 and 10.488 MiB. Argon2id uses 19 MiB per active verification. Ordinary session reads skip password hashing.

With `pg_stat_statements` in an isolated PostgreSQL 19 cluster, 20 public `GET /api/products` requests made zero authentication queries. Twenty signed `GET /api/auth/me` requests made 20 authentication queries in total, resolving session, identity and permissions together. These counts apply to the measured routes. Session creation, revocation and role changes perform separate writes. Public routes have no identity middleware. The shared HTTP policy still validates the request and applies headers.

## Streaming files

Run `node scripts/bench-files.mjs 256 2048` separately. The [transfer benchmark](../scripts/bench-files.mjs) generates a repeated random block, uploads it raw, resumes in two ranges and pairs a chunked multipart upload with a download of the original. It then downloads the new file and checks cancellation. All SHA-256 checks matched. The first five rate columns are MiB/s including client hashing.

| Size | Raw upload | Resume | Concurrent multipart | Concurrent GET | Final GET | Process peak MiB | Cumulative CPU seconds |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 MiB | 937 | 374 | 876 | 281 | 421 | 11.80 | 2.016 |
| 2,048 MiB | 901 | 435 | 328 | 476 | 462 | 12.72 | 15.406 |

Server working set started at 8.85 MiB and finished at 10.79 MiB. The peak covers both transfers since startup. A probe made 393 requests per route during the concurrent 2 GiB phase. Cached settings had p50 / p95 / p99 of 0.439 / 0.839 / 1.169 ms and SSR about had 0.355 / 0.729 / 1.326 ms. A fifth simultaneous upload received 429 and the four stalled uploads were cleaned up on disconnect. The direct Windows loopback measurements include filesystem caching. WAN speed, proxy limits and persistence to physical media will vary.

## Browser behavior

Chrome reported 20,807 encoded JS bytes for the home page, 103,535 for the public workspace and 88,964 for the product with an island. The home page only loaded the site script. The Vite report for the site script remained 69.95 kB (21.02 kB gzip) after reorganization. The workspace entry went from 41.64 to 41.65 kB (14.98 to 14.99 kB gzip).

Broadcasts reached all 128 subscribers. Three first-to-last spreads measured 8.9, 6.7 and 9.4 ms. After forced collection on the same product view, the 5, 25 and 45 round-trip checkpoints each showed 17 documents, 757 nodes and 179 listeners. Heap samples were 2,837,768, 2,955,644 and 2,997,308 bytes. Longer runs are needed to characterize long-term memory use.

## Verification

The [regression audit](audit.md) lists the routes, browser and proxy checks, findings and limits. The [Ubuntu release workflow](../.github/workflows/ubuntu-release.yml) downloads and exercises the Linux artifact. The results above were recorded on Windows. Dependency checks covered 201 Rust packages against 1,712 RustSec advisories and the locked npm tree. Neither audit reported a vulnerability. Four direct Rust declarations were added for Argon2id, constant-time comparisons, URL encoding and SHA-256. Six packages were added to Cargo.lock including transitive dependencies. No npm dependency was added.
