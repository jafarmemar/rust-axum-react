# Database and cache boundaries

## Optional PostgreSQL

No `DATABASE_URL` means no pool. The examples still work. With a configured URL, `framework::database::connect` opens the pool before listening. Connection failures abort startup visibly without logging the URL. No compile-time query macros, migrations, seeds or table creation are involved.

For a local development database with suitable local authentication, set the variable in the launching process.

```powershell
$env:DATABASE_URL = 'postgresql://app@127.0.0.1:5432/example?sslmode=disable'
cargo run --locked
Remove-Item Env:DATABASE_URL
```

Use a secret provider or a private process environment for real credentials. Do not copy passwords into commands, Git or `config.json`. SQLx uses PostgreSQL and Tokio only, without a TLS provider. Use local or separately secured database transport. A public HTTPS proxy does not secure database traffic.

The pool caps connections at eight, with three seconds for acquisition, a 64-statement cache per connection and a PostgreSQL statement timeout of four seconds. Tune against the number of application processes and the server connection budget.

`src/app/repository.rs` demonstrates a schema-free public setting. The optional PostgreSQL value `strata.label` is read with `current_setting`. Missing or empty values fall back to the sample label. This value is public, limited to 60 characters and escaped for HTML. No table is required for public settings. For login with PostgreSQL apply the [auth schema](auth.md#postgresql) or disable authentication. The demonstration catalogue remains virtual.

```rust
sqlx::query_scalar("SELECT left(COALESCE(NULLIF(current_setting($1, true), ''), $2), 60)")
    .bind("strata.label")
    .bind("Reference series")
    .fetch_one(pool)
    .await
```

Keep SQL text static and bind values. For identifiers that cannot be bound, map validated options to fixed SQL fragments. For unrelated reads use `tokio::try_join!` with the pool and a bounded number of futures. For dependent writes begin one transaction, execute on `&mut *tx` and commit before invalidating. The [database test](../tests/database.rs) exercises concurrent reads, commit, rollback and error handling. Use keyset pagination for large public lists. For exports, consume `fetch` as a stream with backpressure and account for the occupied connection.

## Opt in by call site

| Level | Owner | Stored value | Identity |
| --- | --- | --- | --- |
| Data | `Catalog::settings` | `Arc<Settings>` | `data`, `settings`, `public` |
| API | `GET /api/settings` | Serialized JSON bytes | `json`, `settings`, `public` |
| HTML | `GET /products/{slug}` | Rendered bytes | `html`, `html-fragment` or `html-products`, `settings`, origin and path |

`X-Cache` reports `MISS`, `HIT` or `BYPASS` on opted-in responses. The examples share 128 response slots and eight data slots. All other handlers compute directly. The shared cache contains public output only. Keep the identity complete if adding query options, locale, pagination or representation variants. Current product pages use the slug and origin only. The article language has its own URL. Avoid shared caches entirely for personalized data unless the isolation policy has been explicitly designed and tested.

A small typed example using the same API as the service follows.

```rust
let cache = Cache::new(32);
let key = Key::new("data", "navigation", "en-US");
let loaded = cache.get_or_try_init(key.clone(), || async {
    Ok::<_, std::io::Error>(std::sync::Arc::new(vec!["Home", "Journal"]))
}).await?;
cache.invalidate(&key);
cache.invalidate_group("navigation");
cache.invalidate_namespace("data");
cache.clear();
```

The mutex protects a bounded map of per-key Tokio cells. Release the map lock before awaiting a loader. Concurrent readers share the first successful result. Errors and cancellation leave the cell retryable. Invalidation removes the cell. An already waiting reader can finish with the earlier value, but its detached cell cannot overwrite a newly loaded value. Do not recursively load the same key inside its own initializer.

At capacity, a new key evicts an arbitrary idle entry. With all slots in use, a distinct key loads uncached. This trades exact LRU ordering for a small implementation and a short bounded scan. Count limits include empty retryable slots. They do not measure bytes or bound values still held by callers. Bound inputs and outputs separately. The sample limits slug, origin, label and list sizes. Large or unbounded objects should bypass this cache.

## Demonstrate invalidation

On a local machine with no `DATABASE_URL`, run the following in a fresh PowerShell session.

```powershell
$env:DEMO_WRITES = '1'
cargo run --locked
```

Use another PowerShell window. Adjust the port to match `config.json`.

```powershell
$site = 'http://127.0.0.1:3000'
(Invoke-WebRequest "$site/api/settings" -UseBasicParsing).Headers['X-Cache']
(Invoke-WebRequest "$site/api/settings" -UseBasicParsing).Headers['X-Cache']
Invoke-RestMethod "$site/api/settings" -Method Put -ContentType 'application/json' -Headers @{Origin=$site} -Body '{"label":"Second edition"}'
Invoke-RestMethod "$site/api/settings"
```

The first two reads on a fresh process yield a miss then a hit. The write returns 204. The next read rebuilds JSON from refreshed settings. Reload `/products/example-product` to see the new label. The change is in memory only. Stop the process and remove `DEMO_WRITES` from the launching session afterward.

The document, main fragment and product outlet share the invalidation group. Catalogue batches are bounded and uncached. Private files bypass these stores.

The PUT is disabled by default and with a pool. Enabling it requires a local origin, matching Host and JSON. These checks are no substitute for authentication. Keep the demo disabled behind public proxies. Only a successful update calls `invalidate_settings`. Invalidate data first and then all derived outputs. `Catalog::clear` clears both stores. There is no TTL, background sweep, cross-process coordination or automatic response to external database edits. In multi-instance deployments signal each process or skip this cache for data that must stay synchronized.

See the [SQLx pool options](https://docs.rs/sqlx/latest/sqlx/pool/struct.PoolOptions.html) for configuration details.
