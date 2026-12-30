# Architecture and routing

A single crate gives the executable one ownership boundary. `main.rs` reads runtime options, optionally opens one PostgreSQL pool and binds the listener. `lib.rs` merges Axum routers and applies shared policy. Tests can pass the same `Router` to Tower's `ServiceExt::oneshot` or use the real listener.

```text
HTTP request
  ├─ /assets/{name}                    embedded bytes
  ├─ /api/*                            JSON handlers ───┐
  ├─ /ws                               socket session  │
  ├─ /admin/* or /account/*            React shell      │
  └─ public routes                     Askama views ────┤
                                                        ↓
                                                 Catalog service
                                                        ↓
                                        virtual records or SQLx repository
```

Each request clones an `Arc<App>`. The state contains shared services, head defaults, asset URLs, socket permits and shutdown signaling. There is no separate runtime for the frontend or per-record initialization. Four Tokio workers are a baseline for this sample. Measure real workload and CPU limits before tuning.

## Choose a route

| Need | Registration | Client behavior |
| --- | --- | --- |
| Public document | `app/pages.rs` with `get(handler)` | A full page on direct access, a fragment on boosted links |
| Small interactive area | An island host inside a public template | React mounts only that subtree |
| Independent client workspace | `workspace("/account", "Account")` | Axum serves the shell on refresh and React Router handles inner navigation |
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

## Add a WebSocket

Register another explicit path, for example `.route("/ws/updates", get(updates))`, and reuse the policy in `app/websocket.rs`. For several message types on one connection, define a tagged Serde payload and reject invalid messages before dispatch. The demo simply echoes text and binary data.

- Reject missing, duplicate or mismatched origins on a valid upgrade. Browser clients use `new WebSocket('/ws')`. A non-browser client must set the exact HTTP origin. This is a browser boundary. Use real authentication for privileged operations.
- Reserve a permit before upgrading. At most 256 sessions can run. Frames and messages are limited to 16 KiB, the read buffer starts at 4 KiB and the write buffer is capped at 32 KiB.
- Each session receives one message and awaits one send. A slow write gets three seconds. Idle reads time out after 60 seconds. Ping and pong handling uses the WebSocket implementation. If adding fan-out, use a bounded channel and define behavior for lagging consumers.
- Ctrl+C or Unix SIGTERM triggers the watch channel. Axum stops accepting requests, sessions send a going-away close and the server waits for permits and pool closure. Shutdown has a 12-second deadline.

## Reuse the base

Copy the crate and frontend with both lockfiles. Start by replacing `src/app/repository.rs`, route examples, branding and site defaults. Keep the framework modules, shared layouts and tests for the contracts you use. Add features behind specific routes. Remove unused demo endpoints and registries as the application takes shape. Keep process-local state in mind when adding replicas.

See [Axum upgrades](https://docs.rs/axum/latest/axum/extract/ws/struct.WebSocketUpgrade.html) and [React Router BrowserRouter](https://reactrouter.com/api/declarative-routers/BrowserRouter) for the corresponding extension points.
