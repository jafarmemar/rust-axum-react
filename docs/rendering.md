# Pages, metadata and interactivity

## Add a public page

Create `templates/pages/contact.html` with body content only. Put reusable fragments in `templates/components/`. The home template has a macro for repeated cards. The layouts include shared head, navigation and footer components. Askama compiles these templates into the crate.

Add a page type and handler in `src/app/pages.rs`. Register `.route("/contact", get(contact))`. The example uses the imports already in that module.

```rust
#[derive(Template)]
#[template(path = "pages/contact.html")]
struct Contact;

impl PageTemplate for Contact {
    const HEAD: Head<'static> = Head {
        title: Some("Contact · Strata"),
        lang: Some("en-US"),
        dir: Some(Direction::Ltr),
        names: &[("description", "How to contact the team")],
        ..Head::EMPTY
    };
}

async fn contact(Shared(app): Shared<State>, view: View) -> Page {
    view.page(&app.site, Meta {
        path: "/contact",
        section: "contact",
        head: Head::EMPTY,
    }, Contact)
}
```

For a dynamic family follow `product` or `article`. Extract `Path(slug)`, validate it, get one model, return the actual 404 view if missing and build the canonical path from the model. The same template works for newly added records. Never concatenate untrusted HTML. Askama escapes data in text and quoted attributes, including JSON props. Only `Document<T: Template>` renders a typed subtemplate with `safe`.

### Set a title per slug

Set `meta_title` alongside the record's visible heading. The `page_title` helper in `src/app/pages.rs` passes this full title to `Meta.head.title`. A missing or blank value falls back to the heading followed by ` · Strata`. The Open Graph title follows that result unless explicitly overridden. No changes to the URL, template, visible heading or JSON schema are necessary.

| Record | Visible heading | Document and Open Graph title |
| --- | --- | --- |
| `/products/module-42` | Module 42 | Module 42 specifications · Strata |
| `/products/module-43` | Module 43 | Module 43 · Strata |
| `/blog/navigation` | Following a link | How internal links work · Strata |

For database-backed products, read the optional title with the existing record. After editing a cached title invalidate both document and fragment entries for that record. See [cache invalidation](data.md).

## Override one tag at a time

| Precedence, highest first | Location | Example |
| --- | --- | --- |
| Page | `Meta.head` in the handler | `/blog/fa` changes title, description, language and direction |
| Template | `PageTemplate::HEAD` beside its Askama model | `Article` sets `en-US`, `ltr`, author and article type |
| Site | `App::new` in `src/app/mod.rs` | Default title, description, robots and site name |
| Browser | Attribute omitted | `/` leaves both `lang` and `dir` unset |

The browser handles unspecified language and direction. An absent value at a higher level inherits the lower value. `Head::EMPTY` inherits everything. A page may set only one field. Use lower-case, trusted tag keys. Values can be dynamic. The following page keeps all unrelated template values.

```rust
Head {
    title: Some("پیش‌نمایش"),
    lang: Some("fa-IR"),
    dir: Some(Direction::Rtl),
    names: &[("robots", "noindex"), ("description", "نسخهٔ پیش‌نمایش")],
    properties: &[("og:type", "article"), ("og:title", "پیش‌نمایش مطلب")],
}
```

`Direction` supports `Ltr`, `Rtl` and `Auto`. `names` becomes `<meta name="…">` and `properties` becomes `<meta property="…">`. `ResolvedHead::resolve` merges by key and derives missing Open Graph title, URL and description from the final values. Canonical URLs use the request origin and the page's `path`. Query variants that change indexable content need an intentional canonical policy and cache key.

`templates/components/html.html` emits root attributes and `metadata.html` emits the fully resolved head. Charset, viewport and HTMX policy belong to the layout. Keep these out of the managed tag collection. The resolved data also travels in an escaped `data-head` attribute. `frontend/head.js` replaces managed tags with DOM calls and removes obsolete root attributes. This extra data keeps HTMX history snapshots self-contained. No per-page inline scripts are necessary.

## Navigation

- Use a normal `<a href="/admin/settings">Settings</a>` in an Askama template or JSX for links crossing workspaces and public pages. `frontend/site.js` delegates same-origin HTML clicks to `htmx.ajax`. Within a workspace use React Router's `Link` or `NavLink`. Those links handle their own click first. No additional routing configuration is required on a link.
- Requests synchronize on `#content` and swap its children. The header and footer persist. The main region gets keyboard focus and the window scrolls up. Pending navigation sets `aria-busy`. Failed requests keep the current page and show an alert. A direct missing URL returns an HTML 404.
- `HX-Request: true` selects a fragment unless `HX-History-Restore-Request` is true. Both headers are listed in `Vary`. The full response is available at the same URL with JavaScript off.
- `hx-history-elt` scopes snapshots to the main element. HTMX stores up to eight snapshots. An island host disables snapshots for that page to avoid restoring a copy of live React DOM. On a history miss, the server sends a full document and HTMX extracts the main region. On a restore failure the browser reloads the URL.
- Inner React Router entries retain their history state. Back and Forward within a mounted family keep its root alive. Crossing families restores the destination through HTMX. Leaving the view unmounts its React roots and ends their effects. Local widget state is recreated on the next mount. Store data that must outlive a view in the application or its session.
- The HTML page `/live` participates in navigation. The transports `/api`, `/ws` and their descendants, assets, external URLs, downloads, local fragment jumps, new tabs and modified clicks keep native behavior. Use `hx-boost="false"` for any additional non-HTML destination. Keep sensitive pages out of HTMX history even with `Cache-Control: no-store`.
- Loading, hovering and focusing a link do not fetch its destination. Vite module preload is disabled. A workspace imports React Router only once its host is present. Live and counter code stay in separate modules.

## Add an island

Use an allowlisted import in `frontend/islands/index.js`. Follow `counter.jsx` for props and `echo.jsx` for resource cleanup.

```html
<div data-island="counter" data-when="visible" data-props="{{ props }}"
     hx-disable hx-history="false">
  <noscript>Enable JavaScript to adjust the preview quantity.</noscript>
</div>
```

Generate `props` with Serde. Do not mark the string safe. The host owns the scheduling policy. Omit `data-when` for immediate loading, use `idle` for idle time with a deadline, or `visible` for intersection-based loading. Unsupported scheduling APIs fall back to immediate loading.

An island module validates inputs, calls `createRoot(host)`, renders a component and returns the root. A weak map guards each host while imports are pending. HTMX cleanup cancels scheduled work and unmounts the root. A late import checks host identity before mounting. Keep React imports inside lazy modules or SPA entries. The HTML has no React hydration contract.

## Add a workspace

Register another `workspace("/team", "Team")` in `pages::routes`. It handles the exact path, trailing slash and nested paths. Update the family selection and route declarations in `frontend/apps/main.jsx`. The shared document includes a workspace heading and an isolated `#app` host. Each mounted workspace uses one browser router at the supplied basename. The shell sets `noindex` and serializes its resolved defaults. The `pages` map overrides individual route fields, including `names`, `properties`, `lang` and `dir`. React updates tags on client navigation. Deep links initially receive the family shell. Unknown inner routes show a client-side missing view with shell status 200.

## Styling

`frontend/styles/site.css` imports Tailwind and declares the shared theme. The Vite plugin scans Askama templates and JavaScript/JSX. Use complete utilities such as `text-accent` or `md:grid-cols-2`. Computed utility fragments cannot be discovered reliably. Explicit CSS handles the six dynamic module tones. Cargo tracks template changes so new utility classes are included in release builds.

Further reading includes [Askama templates](https://docs.rs/askama/latest/askama/derive.Template.html), [HTMX history](https://htmx.org/docs/#history), [React roots](https://react.dev/reference/react-dom/client/createRoot) and [Tailwind source detection](https://tailwindcss.com/docs/detecting-classes-in-source-files).
