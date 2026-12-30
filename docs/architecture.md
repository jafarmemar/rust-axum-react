# Architecture and routing

A single crate gives the executable one ownership boundary. `main.rs` reads runtime options, optionally opens one PostgreSQL pool and binds the listener. `lib.rs` merges Axum routers and applies shared policy. Tests can pass the same `Router` to Tower's `ServiceExt::oneshot` or use the real listener.

```text
HTTP request
  ├─ /assets/{name}                    embedded bytes
  ├─ /api/files[/{id}]                 optional private file store
  ├─ /api/*                            JSON handlers ───┐
  ├─ /ws, /ws/public, /ws/private      socket sessions │
  ├─ /admin/* or /account/*            React shell      │
  └─ public routes                     Askama views ────┤
                                                        ↓
                                                 Catalog service
                                                        ↓
                                        virtual records or SQLx repository
```

Each request clones an `Arc<App>`. The state contains shared services, head defaults, asset URLs, socket permits and shutdown signaling. There is no separate runtime for the frontend or per-record initialization. Runtime options are read before constructing Tokio. The default uses the available logical CPU count. [Worker settings](deployment.md#runtime-contract) take effect on restart. Measure real workload and CPU limits before tuning.

## Choose a route

| Need | Registration | Client behavior |
| --- | --- | --- |
| Public document | `app/pages.rs` with `get(handler)` | A full page on direct access, a fragment on internal HTML links |
| Small interactive area | An island host inside a public template | React mounts only that subtree |
| Independent client workspace | `workspace("/account", "Account")` | Same HTML navigation contract as public pages, React Router for inner links |
| Data endpoint | `app/api.rs` nested at `/api` | JSON status and body |
| Persistent duplex transport | `/ws` in `lib.rs` | Axum owns an upgraded session |

Use concrete application services before adding abstraction. The SSR and API handlers for product details both call `Catalog::product`. It validates one slug and requests one item from `repository::product`. The catalogue list enforces `1..=50` and only constructs the requested slice. One million numbered modules and an example item occupy no precomputed collection. For a real catalogue replace the virtual lookup with an indexed parameterized query. Keep a single route and template.

## Add a JSON endpoint

Add a function in `src/app/api.rs` and register it in `routes()`. The existing detail pattern is small.

```rust
async fn product(Path(slug): Path<String>) -> Result<Json<Product>, StatusCode> {
    Catalog::product(&slug).map(Json).ok_or(StatusCode::NOT_FOUND)
}
```

Add `.route("/products/{slug}", get(product))` only once. The parent already adds `/api`. Use `Shared(app): Shared<State>` for service access. Deserialize query or JSON structs with `deny_unknown_fields` when unexpected fields should fail. Put the body extractor last. The example middleware normalizes API failures, including extractor and size errors, to `{"error":"Bad Request","status":400}` with the appropriate HTTP status. It preserves `Allow` on 405. Adapt the error model if adding safe field-level errors or authentication challenges.

Separate authenticated methods with Axum's `route_layer` on their own router and merge it into the API router. Authenticate and authorize before calling a private service or reading cached data. The example workspaces are public. The local demo write is described in [data.md](data.md).

## HTTP errors and files

Return a `StatusCode` or a response with the appropriate protocol headers. For example, `Catalog::product(&slug).ok_or(StatusCode::NOT_FOUND)?` preserves a real 404. `framework/http.rs` normalizes failures after routing. HTML requests use the single Askama [error template](../templates/pages/missing.html) with `noindex` and safe text. Tagged HTMX failures can replace the main view without changing the status. JSON failures include `status` and `error`. Reserved transport and asset paths cannot fall through to a React shell.

The same path handles invalid input (400), a missing credential (401), denied origin (403), absent resource (404), unsupported method (405), upload limits (413), range failure (416), busy store (429), internal failure (500) and temporary unavailability (503). Preserve `Allow`, `WWW-Authenticate`, `Retry-After` and `Content-Range` where provided. Never forward a raw backend error to a client. After a successful upgrade use WebSocket close frames. After download headers have been sent, log the failure and end the stream.

[File routes](transfers.md) are merged after the ordinary size and timeout layers and before the outer HTTP policy. Their own access check, quotas, deadlines and permits apply only to that router.

## Add a WebSocket

Open `/live` for a working example. Its public and private connections start when the live component mounts. The optional echo loads when its section becomes visible. Leaving the page closes the connections.

| Path | Client input | Server output |
| --- | --- | --- |
| `/ws/public` | Read-only | Current simulated price in integer cents, then one update per second for all subscribers |
| `/ws/private` | Text `+1` or `-1` | Current quantity (0–9999) and changes for every tab in the same session |
| `/ws` | Text or binary | The same message on the originating socket |

`app/live.rs` owns the public publisher and session registry. One Tokio watch channel distributes a preformatted price. The producer sleeps without a timer while there are no subscribers. A separate watch channel per session applies quantity mutations atomically. Slow receivers see the latest value and may skip intermediate values. The client keeps 32 chart points and calculates the example total from its two current values. For an ordered ledger, persist events and implement replay separately.

`/live` creates a one-hour, opaque HttpOnly cookie on a full or partial visit. A private upgrade looks up the cookie in the server registry. Missing, duplicate, unknown and expired tokens fail with 401. A URL parameter cannot select another user. The process holds at most 1,024 session entries. When full, it evicts the oldest inactive entry. Reloading within the session restores the current quantity. A server restart clears demo sessions.

For real accounts, authorize upgrades against the authenticated user and route service updates to that user's channel. Do not accept client-supplied recipient IDs. Multiple processes require a shared identity store and an update transport between instances. To add a channel, register its exact route in `lib.rs`, extend `Channel::open` and define allowed commands and updates in `app/websocket.rs`.

- Reject missing, duplicate or mismatched origins on a valid upgrade. Browser clients use `new WebSocket('/ws')`. A non-browser client must set the exact HTTP origin. This is a browser boundary. Use real authentication for privileged operations.
- Reserve a permit before upgrading. At most 256 simultaneous sockets can run across all paths. Frames and messages are limited to 16 KiB, the read buffer starts at 4 KiB and the write buffer is capped at 32 KiB.
- Each socket awaits its own sends with a three-second deadline. Streams ping every 25 seconds. Idle reads time out after 60 seconds. The private socket also ends when its session expires.
- Ctrl+C or Unix SIGTERM triggers the watch channel. Axum stops accepting requests, sessions send a going-away close and the server waits for permits and pool closure. Shutdown has a 12-second deadline.

## Reuse the base

Copy the crate and frontend with both lockfiles. Start by replacing `src/app/repository.rs`, route examples, branding and site defaults. Keep the framework modules, shared layouts and tests for the contracts you use. Add features behind specific routes. Remove unused demo endpoints and registries as the application takes shape. Keep process-local state in mind when adding replicas.

See [Axum upgrades](https://docs.rs/axum/latest/axum/extract/ws/struct.WebSocketUpgrade.html) and [React Router BrowserRouter](https://reactrouter.com/api/declarative-routers/BrowserRouter) for the corresponding extension points.
