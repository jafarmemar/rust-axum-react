# Pages, metadata and interactivity

## Add a public page

Create `templates/pages/contact.html` with body content only. Put reusable fragments in `templates/components/`. The home template has a macro for repeated cards. The layouts include shared head, navigation and footer components. Askama compiles these templates into the crate.

Add a page type and handler in `src/app/pages.rs`. Register `.route("/contact", get(contact))`. Add `use crate::framework::head::Direction;` for the direction override.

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
    view.page(app.site()?, Meta {
        path: "/contact",
        section: "contact",
        head: Head::EMPTY,
    }, Contact)
}
```

For a dynamic family follow [product](../src/app/pages/products.rs) or [article](../src/app/pages/blog.rs). Extract `Path(slug)`, validate it, get one model, return the actual 404 view if missing and build the canonical path from the model. The same template works for newly added records. Never concatenate untrusted HTML. Askama escapes data in text and quoted attributes, including JSON props. Use `safe` only for typed subtemplates like `Document<T: Template>` content and the catalogue `Batch`.

### Set a title per slug

Set `meta_title` alongside the record's visible heading. The `page_title` helper in `src/app/pages.rs` passes this full title to `Meta.head.title`. A missing or blank value falls back to the heading followed by ` · Strata`. The Open Graph title follows that result unless explicitly overridden. No changes to the URL, template, visible heading or JSON schema are necessary.

| Record | Visible heading | Document and Open Graph title |
| --- | --- | --- |
| `/products/module-42` | Module 42 | Module 42 specifications · Strata |
| `/products/module-43` | Module 43 | Module 43 · Strata |
| `/blog/navigation` | Following a link | How internal links work · Strata |

For database-backed products, read the optional title with the existing record. After editing a cached title invalidate document, main and outlet entries for that record. See [cache invalidation](data.md).

## Override one tag at a time

| Precedence, highest first | Location | Example |
| --- | --- | --- |
| Page | `Meta.head` in the handler | `/blog/fa` changes title, description, language and direction |
| Template | `PageTemplate::HEAD` beside its Askama model | `Article` sets `en-US`, `ltr`, author and article type |
| Site | `App::configured` in `src/app/mod.rs` | Default title, description, robots and site name |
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

`templates/components/html.html` emits root attributes and `metadata.html` emits the fully resolved head. Charset, viewport and HTMX policy belong to the layout. Keep these out of the managed tag collection. The resolved data also travels in an escaped `data-head` attribute. `frontend/lib/head.js` replaces managed tags with DOM calls and removes obsolete root attributes. This extra data keeps HTMX history snapshots self-contained. No per-page inline scripts are necessary.

## Nested layouts

[Askama template inheritance](https://askama.rs/en/latest/template_syntax.html) connects `layouts/root.html` (document and persistent footer), `layouts/site.html` (header and page metadata) and `layouts/products.html` (catalogue tools and product outlet). The last layout wraps the inherited `page` block. The ordinary page model still renders only its own body.

```html
{% extends "layouts/site.html" %}
{% block page %}
  {% if !doc.view.product_slot %}
    <div data-layout="products"><aside>Shared tools</aside>
    <div id="products-outlet" tabindex="-1">
  {% endif %}
  {{ super() }}
  {% if !doc.view.product_slot %}</div></div>{% endif %}
{% endblock %}
```

To add another family, follow `ProductsLayout` in `framework/rendering.rs`. Select it from the server-owned section, check the incoming layout hint only for a matching partial or history request and retarget the matching outlet. Keep route-dependent markup and `data-head` inside the outlet. The note island is outside it. Opening the note and changing products preserves the same textarea and React root. Leaving the catalogue disposes it. Keep authorization independent of all representation headers.

## Navigation

- Use a normal `<a href="/admin/settings">Settings</a>` in an Askama template or JSX for links crossing workspaces and public pages. `frontend/site.js` delegates same-origin HTML clicks to `htmx.ajax`. Within a workspace use React Router's `Link` or `NavLink`. Those links handle their own click first. No additional routing configuration is required on a link.
- Requests synchronize on `#content` and swap its children. The header and footer persist. The main region gets keyboard focus and the window scrolls up. Pending navigation sets `aria-busy`. An expected HTML error such as a missing record keeps its status and swaps its error body via `X-HTML-Error`. Transport failures and untagged server errors retain the current page with an alert.
- `HX-Request: true` selects a fragment unless `HX-History-Restore-Request` is true. `X-Layout: products` lets the server send only `#products-outlet` content and `HX-Retarget`. `X-Batch: products` requests a list slice. All four headers participate in `Vary`. The full response is available at the same URL with JavaScript off.
- `hx-history-elt` scopes snapshots to the main element. HTMX stores up to eight snapshots. An island host disables snapshots for that page to avoid restoring a copy of live React DOM. On a history miss, HTMX extracts the main region or replaces a matching outlet. A bounded map keeps up to 24 URL offsets, including zero. Long lists recover the batches needed to reach an old position within the DOM budget.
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

Register another `workspace("/team", "Team")` in `pages::routes` when the API is enabled. For private pages wrap the router in `access::protect`, update the return path rules and align the checks in `Session.jsx`. It handles the exact path, trailing slash and nested paths. Update the family selection and route declarations in `frontend/apps/main.jsx`. The shared document includes a workspace heading and an isolated `#app` host. Each mounted workspace uses one browser router at the supplied basename. The shell sets `noindex` and serializes its resolved defaults. The `pages` map overrides individual route fields, including `names`, `properties`, `lang` and `dir`. React updates tags on client navigation. Deep links initially receive the family shell. Add the allowed suffixes to `workspace` in `src/app/pages/workspace.rs`. An unknown direct path returns 404. The client wildcard also renders a missing view. The pathless parent with `<Outlet />` in `Workspace` keeps the Compact view setting while settings, catalogue and files change below it.

## Images and optional content

Use [native lazy loading with real URLs](https://developers.google.com/search/docs/crawling-indexing/javascript/lazy-loading) in the initial document. [Next.js image properties](https://nextjs.org/docs/app/api-reference/components/image) and [image guidance](https://nextjs.org/docs/app/getting-started/images) inform the defaults. The browser handles scheduling. Images need no React runtime on an SSR list.

```html
{% import "components/image.html" as images %}
{% call images::image("/photos/item.webp", "Front panel", 800, 600,
   srcset="/photos/item.webp 800w, /photos/item-small.webp 400w",
   sizes="(max-width: 480px) 100vw, 400px", placeholder="bg-mint") %}{% endcall %}
```

Use paths that your application serves. For eager rendering pass `loading="eager", priority="high"`. The hero and first main catalogue image are eager. Other images default to lazy with async decoding. Explicit dimensions reserve space. `images::module` demonstrates a `picture` with a mobile source. Add `source type="image/avif"` or WebP variants from prepared files as appropriate. Prepare raster sizes on ingestion or at build time. The virtual modules use small SVG templates. For a known critical image only, override `image_preload` on a document layout with `<link rel="preload" as="image" href="/images/stack.svg">`. No layout enables it by default.

```jsx
import { Image } from '../components/Image.jsx'
<Image src="/images/module/2" width={640} height={400} alt="Module 2" />
```

The JSX helper also accepts `priority`, `loading`, `srcSet`, `sizes` and a background utility in `className`. Wrap it in `picture` for art direction.

### HTML sections

`/products?page=2` renders its own title, canonical, 18 items, image URLs, and real previous and next links. Page 1 canonicalizes to `/products`. Out-of-range pages return 404. These URLs work with scripts disabled. For a static article or detail page just use the image macro and omit `data-feed`.

For an incremental section, use the [catalogue batch](../templates/components/catalogue.html) and the [products view](../templates/pages/products/index.html). Set the query size in the handler (`BATCH_SIZE`), wrap a typed batch in `<div data-feed data-max-batches="3">` and mark each group with `data-batch-page`. A real `<a rel="next" data-more="products" href="/products?page=2">Next page</a>` is both the sentinel and the fallback. The optional `feed.js` observes this link within 240 pixels. HTMX replaces just the link with the new cards and next link. The server renders only the requested batch. Errors leave a retry link. A removed section disconnects the observer and aborts its request.

The URL and head describe the original SSR page while supplementary cards append. After three groups (54 cards) following the next link starts a new page and releases the previous DOM. Use direct links when each page jump should change history. Omit the next link at the end of the dataset.

### JSON sections

`/workspace/catalogue`, `/admin/catalogue` and `/account/catalogue` lazy-load [Catalogue.jsx](../frontend/apps/pages/Catalogue.jsx). The feed fetches `/api/products?offset=0&limit=12`. A Load more button or optional observer requests the next offset. Each group stops at three batches, then links to the next `?offset=36` group. Set the `batch` prop within the API limit of 1–50. The component shows progress, cancellation, retry and an end state. Each request owns an AbortController. Apply this same component pattern inside an island. For mutable database-backed lists prefer a stable indexed keyset cursor.

## Styling

`frontend/styles/site.css` imports Tailwind and declares the shared theme. The Vite plugin scans Askama templates and JavaScript/JSX. Use complete utilities such as `text-accent` or `md:grid-cols-2`. Computed utility fragments cannot be discovered reliably. Explicit CSS handles the six dynamic module tones. Cargo tracks template changes so new utility classes are included in release builds.

Further reading includes [Askama templates](https://docs.rs/askama/latest/askama/derive.Template.html), [HTMX history](https://htmx.org/docs/#history), [React roots](https://react.dev/reference/react-dom/client/createRoot) and [Tailwind source detection](https://tailwindcss.com/docs/detecting-classes-in-source-files).
