# Authentication and access control

The sample has no preconfigured passwords. Set `authentication` to `false` to leave out sign-in, role management, private workspaces and the account socket. The public workspace, anonymous live demo and bearer-protected file store are independent. Switches take effect at startup. See [server modes](../README.md#choose-a-server).

## Try a local account

For one disposable process, leave `DATABASE_URL` unset. Generate a hash with the executable, supplying a 12–256 byte password on standard input. Never store a password or hash in the repository. This Bash example uses the packaged Linux file and jq only to prepare the environment.

```bash
bin=./build/rust-axum-react-x86_64
read -rs -p 'Temporary password: ' pass
hash=$(printf '%s' "$pass" | "$bin" --hash-password)
unset pass
export AUTH_USERS=$(jq -cn --arg hash "$hash" '[{username:"operator",passwordHash:$hash,roles:["Admin"]}]')
unset hash
"$bin"
```

PowerShell can use the same hash command. This local example uses an ASCII password to work with Windows PowerShell's native pipe encoding.

```powershell
$bin = '.\build\rust-axum-react-x64.exe'
$credential = Get-Credential -UserName operator -Message 'Local demo account'
$hash = $credential.GetNetworkCredential().Password | & $bin --hash-password
if ($LASTEXITCODE) { throw 'Could not hash the password' }
$env:AUTH_USERS = ConvertTo-Json -Compress -InputObject @(@{
  username = 'operator'
  passwordHash = $hash
  roles = @('Admin')
})
Remove-Variable credential, hash
& $bin
```

Visit `/login` or a protected deep link. Stop the instance and clear `AUTH_USERS` afterward. Memory storage is for single-process testing. At most 256 users and 1,024 sessions live in one process. A restart loses sessions and role edits. Each account can have up to 16 sessions in either store.

## PostgreSQL

Use the [optional pool](data.md) and apply [src/framework/database/auth.sql](../src/framework/database/auth.sql) once with a migration owner before using SQL sessions. The executable never migrates a database. Leave `AUTH_USERS` unset. With authentication disabled the catalogue works without the auth schema. Use a separate provisioning role for user records and role definitions. Bind the username and the complete generated PHC string. For example, in one SQLx transaction run the following statements with bound parameters.

```sql
INSERT INTO auth.users(username, password_hash) VALUES ($1, $2) RETURNING id;
-- Bind the returned id and the chosen role in the second statement.
INSERT INTO auth.user_roles(user_id, role) VALUES ($1, $2);
```

The runtime role needs schema usage, reads on users, user_roles, role_permissions and sessions, plus insert/delete on sessions and user_roles. The login row lock and the role editor need UPDATE privilege on at least one users column for `SELECT FOR UPDATE`. Restrict it to a column such as `enabled`. Keep provisioning and DDL outside HTTP. Keep the two [role definitions](../src/app/access.rs) and seed data aligned. Use a dedicated database or trusted database roles for the notification channel.

A protected request looks up the token digest, current enabled user and distinct permissions together. There is no shared session or permission cache. A mutation commits before the next request can observe a grant. Changes to account status or password clear the user's sessions. Login rechecks the verified hash under a row lock. PostgreSQL notifications also close affected account sockets across instances. One pool connection listens only with both sockets and database authentication enabled. A missed notification stream forces revalidation by disconnect. Memory changes signal local subscribers directly.

## Route groups and middleware

Axum matches the route, then applies the [outer HTTP policy](../src/framework/http.rs) for authority, response headers and errors. Optional Tower HTTP tracing uses method and route template. Ordinary routes have a 16 KiB body limit and a ten-second handler timeout. The [file router](transfers.md) has its own authorization, streaming limits and deadlines. `Router::nest` adds the public API prefix. `merge` composes independent route families.

Use [protect](../src/app/access.rs) at the group boundary. It loads the session once and places `Identity` in request extensions. A missing grant always denies access. The handler may extract `Extension(user): Extension<Identity>` and use `user.user_id` in its ownership predicate. The [admin routes](../src/app/access/admin.rs) use the following method-specific pattern.

```rust
let admin = Router::new().route(
    "/api/admin/users",
    get(users).route_layer(middleware::from_fn_with_state("users.read", require_permission)),
);
let protected = protect(admin, app, Some("admin.access"));
```

The group runs before `require_permission`. It checks `admin.access`, then the method checks `users.read` on the same identity. Merge `protected` only once. Anonymous API requests receive 401, missing grants receive 403. Unknown routes retain 404. SSR redirects to `/login?next=…` with 303. Only known internal page paths can be return targets. Keep the allowlist aligned with new private routes. Templates receive a signed user's display data only on private pages. Personal responses use `no-store` and avoid HTMX history snapshots.

| Sample role | Permissions |
| --- | --- |
| Customer | `account.access` and `stream.read` |
| Manager | `admin.access` and `users.read` |
| Admin | All five including `users.manage` |

A user may have zero or several roles. `GET /api/admin/users` returns up to 100 ID/name pairs. `PUT /api/admin/users/{id}/roles` replaces another user's roles with JSON such as `{"roles":["Customer","Manager"]}`. Editing one's own roles is forbidden. Use `GET /api/auth/sessions` and `DELETE /api/auth/sessions/{id}` for owned sessions. Management IDs cannot authenticate a client.

## Browser contracts

`GET /login` and `GET /api/auth/csrf` issue a ten-minute pre-login challenge. Native forms submit a hidden field. [HTMX](../frontend/site.js) also adds the header and follows the same redirects. Use this same-origin JavaScript with user-supplied values in an API client.

```js
async function signIn(username, password) {
  const { csrf } = await (await fetch('/api/auth/csrf')).json()
  const response = await fetch('/api/auth/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf },
    body: JSON.stringify({ username, password }),
  })
  if (!response.ok) throw Error('Sign-in failed')
  return (await fetch('/api/auth/me')).json()
}
async function signOut(user) {
  const response = await fetch('/api/auth/logout', {
    method: 'POST', headers: { 'X-CSRF-Token': user.csrf },
  })
  if (!response.ok) throw Error('Sign-out failed')
}
```

Session writes require matching Origin and CSRF. Use the current session token from `/api/auth/me` for POST, PUT, PATCH and DELETE. Safe reads need no CSRF header. [Session.jsx](../frontend/components/Session.jsx) rechecks on visibility and expiry, aborts requests on unmount and exits on 401. Native `POST /logout` accepts the form token. [Profile](../templates/pages/auth/profile.html) demonstrates permission-sensitive links. The server still enforces every grant. Use `new WebSocket('/ws/account')` after login with the same origin. The upgrade requires `stream.read`. Expiry, permission changes and revocation close the connection. Reconnect after rechecking access. No credential belongs in a URL or Web Storage.

Passwords use [Argon2id](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html) with a fresh salt, 19 MiB, two passes and one lane. Verification runs off the async workers with one or two concurrent slots. The local limiter bounds unsuccessful attempts per client IP to ten per minute and retains up to 4,096 buckets. Use edge limits across replicas. Sessions use [opaque cookies](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html) with 32 random bytes, SHA-256 lookup, rotation at login, a separate domain for CSRF derivation, HttpOnly, SameSite=Lax, Path=/ and no Domain. Trusted HTTPS adds Secure and a `__Host-` prefix. `AUTH_SESSION_SECONDS` defaults to 3600 and accepts 1–604800. Logout deletes the session and expires the cookie. Follow the [proxy contract](deployment.md#reverse-proxy-contract) for public traffic.
