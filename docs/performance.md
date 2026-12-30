# v1.0.0 verification and performance report

Windows loopback measurements on 2026-12-30. “Before” is the previous published v1.0.0 executable from `f1b0cf7`. “After” is the replacement package built from this source tree. Exact binary digests identify the builds despite the unchanged version.

## Environment

| Item | Tested version or condition |
| --- | --- |
| Host | Windows 11 Enterprise 10.0.26300, Intel Core i7-11800H, 16 logical CPUs, 31.7 GiB visible RAM |
| Toolchain | Rust and Cargo 1.100.1, x86_64-pc-windows-msvc, Node 26.11.1, npm 11.20.0 |
| Server | Axum 0.8.9, Tokio 1.55.1, Tower 0.5.3, Tower HTTP 0.7.1, Askama 0.16.1 |
| Data and logs | SQLx 0.9.1, Serde 1.0.230, serde_json 1.0.157, tracing 0.1.45, tracing-subscriber 0.3.24 |
| Frontend | React and React DOM 19.3.1, React Router 8.5.5, HTMX 2.0.11, Tailwind CSS 4.3.5, Vite 8.4.6 |
| Verification | Playwright 1.66.1, Chrome 159.0.8154.113, Oxlint 1.100.0, PostgreSQL 19 for the isolated integration test |
| Profile | Cargo release, optimization level 3, thin LTO, one codegen unit, stripped symbols, 4 workers before, automatic (16) after |
| Transport | Loopback HTTP/1.1 on one machine, no proxy, TLS or database in the benchmark |

Reproduce with `npm ci`, `rustup target add x86_64-unknown-linux-musl`, `npm run build` and `npm run bench`. Set `BROWSER_CHANNEL=chrome` to use installed Chrome or install Playwright Chromium. The [benchmark source](../scripts/bench.mjs) prints raw results. Close other servers on the configured port first.

## Binaries and startup

| Platform | Before bytes | After bytes | Replacement SHA-256 |
| --- | ---: | ---: | --- |
| Windows x64 | 4,172,800 | 4,807,680 | `6eeaad815e756d81db0487b7717503d0cb79767632745fff88c4db2fa0bcfcf4` |
| Linux x86_64 | 3,885,712 | 4,326,576 | `0666839a59b2348f5e0520eabd9a77a040885b90908e39288bfcb603742f6eb5` |

The Windows PE declares machine 0x8664. The Linux binary is ELF64, machine 62, with no interpreter segment. The package now includes multipart parsing and private file handling, additional views, JavaScript and SVG templates. No extra production file is required. The Windows benchmark launches an isolated copy with an empty PATH. It measures launch through the first successful `GET /api/settings` cache miss. The median of seven starts went from 9.479 to 9.869 ms. First launches took 105.041 and 132.474 ms. OS filesystem caches, CPU power state and antivirus activity were uncontrolled.

## HTTP and process cost

Sequential rows used 2,500 keep-alive requests. Concurrent JSON used 16,000 requests across 32 connections. Latencies are client measurements in milliseconds. Products exercise actual cache misses or verified hits. Before and after used the same request workload and percentile calculation.

| Workload | Before req/s | After req/s | Before p50 / p95 / p99 | After p50 / p95 / p99 |
| --- | ---: | ---: | --- | --- |
| JSON products | 8,547 | 8,628 | 0.105 / 0.183 / 0.263 | 0.100 / 0.190 / 0.303 |
| SSR about | 8,537 | 9,088 | 0.099 / 0.187 / 0.237 | 0.097 / 0.169 / 0.256 |
| About fragment | 9,724 | 9,435 | 0.093 / 0.155 / 0.233 | 0.094 / 0.163 / 0.243 |
| Product HTML miss | 8,943 | 8,241 | 0.099 / 0.176 / 0.251 | 0.103 / 0.193 / 0.277 |
| Product HTML hit | 9,717 | 9,177 | 0.092 / 0.161 / 0.228 | 0.094 / 0.166 / 0.254 |
| Settings JSON hit | 10,177 | 10,429 | 0.087 / 0.156 / 0.217 | 0.087 / 0.145 / 0.218 |
| Concurrent JSON | 18,015 | 18,127 | 1.681 / 2.222 / 2.850 | 1.687 / 2.101 / 2.500 |

| Server metric | Before | After |
| --- | ---: | ---: |
| Idle after first response, MiB | 8.742 | 9.168 |
| Working set after 120,000 unique products, MiB | 14.879 | 17.820 |
| Peak working set through HTTP workload, MiB | 16.297 | 18.172 |
| Process CPU through HTTP workload, seconds | 6.109 | 9.344 |

The CPU sample includes eight passes of 128 socket connections and the three 40,000-record cache churn passes. Each pass generates new product URLs. The new full product document includes the family tools, island host and responsive picture. Same-family navigations skip the tools. The first run saw about 8% lower full product miss throughput. Automatic sizing also enables four times as many runtime workers on this host. These single runs include client and OS variability.

A second, back-to-back control used the same four workers on both executables with `BENCH_WORKERS=4` and the same HTTP and socket phases. Absolute rates fell for both builds during this later session. Compare within each pair. The control recorded the following results.

| Control metric | Previous build | Replacement |
| --- | ---: | ---: |
| SSR about, req/s | 4,660 | 4,573 |
| Product HTML miss, req/s | 4,726 | 4,368 |
| Product HTML hit, req/s | 4,952 | 4,939 |
| Concurrent JSON, req/s | 8,496 | 9,475 |
| Server CPU seconds | 12.938 | 10.719 |
| Peak working set, MiB | 13.852 | 14.031 |

Full product misses were slower in both comparisons. For `/products/module-42` the document grew from 4,513 to 5,733 bytes with the new picture and persistent layout. Once inside that layout, a product swap transfers 1,869 bytes of HTML instead of the 2,670 bytes needed to enter the family. For tighter memory budgets try four workers first and measure on the target server. These local runs cannot isolate the contribution of scheduler activity, markup size and system load.

## Streaming files

Run `node scripts/bench-files.mjs 256 2048` separately from the general benchmark. Sizes are binary MiB. The [script](../scripts/bench-files.mjs) generates a repeated random block, streams the raw body with length, downloads it in two validated ranges, streams a chunked multipart upload while downloading the raw file, then downloads the multipart file. SHA-256 matched in all cases. Neither binary transfer nor its body participates in the response cache. The previous package had no file API.

| Size | Raw upload | Resumed download | Multipart during GET | GET during multipart | Final GET | Process peak MiB | Cumulative CPU seconds |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 MiB | 1,196 | 520 | 1,150 | 362 | 549 | 11.95 | 1.422 |
| 2,048 MiB | 1,211 | 598 | 408 | 611 | 795 | 12.45 | 11.359 |

Rates are MiB/s including client hashing. Windows file caching affects throughput. These are local application-level results, without a disk durability barrier or WAN. The server started at 8.71 MiB and finished at 10.44 MiB. The peak covers the whole process since startup, excluding the client and OS file cache. A 2 GiB transfer did not require a correspondingly sized working set.

A separate Node worker sampled cached `/api/settings` and SSR `/about` every 10 ms plus request time during the concurrent phase. At 2 GiB the 318 observations per route had p50 / p95 / p99 of 0.348 / 0.569 / 0.916 ms and 0.250 / 0.464 / 0.687 ms respectively. The two transfers can complete at different times. The probe window ends when both are complete. With four deliberately stalled uploads, a fifth received 429 with Retry-After. Disconnecting all four left the store empty. A paused download was cancelled before deletion.

Exploratory 512 MiB runs with 16, 64 and 256 KiB buffers on an earlier implementation yielded 358, 531 and 529 MiB/s for resumed download and 5.53, 2.77 and 2.33 server CPU seconds for the whole run. The default 64 KiB keeps read-ahead small with comparable measured resume speed to 256 KiB. Multipart framing was refined after this comparison. Use `FILE_BUFFER_KIB` to remeasure on your own disks.

## Browser behavior

Chrome Resource Timing reports encoded body bytes. The home entry still loads one JavaScript module and no React. After compression the added navigation and cleanup logic costs 529 bytes there. The optional feed, catalogue, file UI and note stay in dynamic imports.

| Entry | Encoded JS before | Encoded JS after | Decoded JS after |
| --- | ---: | ---: | ---: |
| Home | 20,139 | 20,668 | 69,482 |
| Product with quantity island | 88,213 | 88,765 | 288,816 |
| Admin | 101,983 | 103,217 | 329,751 |

In a 390 by 640 viewport, the first catalogue picture selected its compact source. The 18th image was absent from initial network requests, loaded on approach and retained the same rendered height. Only two supplementary HTML requests expanded 18 cards to 54. The next anchor opened a fresh page. Direct pagination also worked with JavaScript disabled. The public broadcast reached 128 browser subscribers with three measured first-to-last spreads of 2.6, 8.4 and 5.5 ms.

Chrome DevTools Protocol sampled the same detail view after forced garbage collection. At 5, 25 and 45 list/detail round trips there were 17 document objects, 749 DOM nodes and 177 JS listeners at each checkpoint. JS heap use was 3,050,296, 3,165,020 and 3,215,212 bytes. These short measurements cannot exclude slower leaks.

## Verification

- Cargo formatting, Clippy with warnings denied, 24 ordinary Rust tests and one isolated PostgreSQL integration test passed.
- All 22 Playwright scenarios passed in each of embedded debug, Vite development and packaged Windows modes. A separate Chrome check uploaded a raw file and a multipart pair to an external directory. A fresh copy of the binary in another folder served the original file with authorization.
- Standalone Windows checks covered absent configuration, omitted workers, automatic selection, 1–4 workers, clamping 999 to 16, invalid values, port override forms and the embedded port.
- `npm ci`, Oxlint, frontend compilation and Windows and Linux packaging passed. `npm audit` reported zero vulnerabilities. RustSec scanned 195 packages against 1,712 advisories without a finding. The Axum multipart feature adds six transitive packages. Tokio file I/O uses `fs` and `io-util`. No new direct runtime dependency or browser package was required.
- The [Ubuntu release workflow](../.github/workflows/ubuntu-release.yml) independently downloads and exercises the Linux executable. This report contains Windows measurements only. No live NGINX proxy, remote production server or forced power loss was tested.
