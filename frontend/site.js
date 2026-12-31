import htmx from 'htmx.org'
import { rememberScroll, enterPage } from './lib/scroll.js'
import { applyHead } from './lib/head.js'
import { mountIslands, disposeIsland } from './islands/index.js'

const main = document.querySelector('#content')
const error = document.querySelector('#navigation-error')
let currentPage
let restoring
let routerEntry
const feeds = new WeakMap()
window.addEventListener('strata:logout', () => {
  htmx.ajax('GET', '/', { source: main, target: main, push: 'true' }).catch(() => location.replace('/'))
})
function layout() {
  return main.querySelector('[data-layout]')?.dataset.layout
}

function syncPage() {
  const page = main.querySelector('[data-page]')
  if (!(page instanceof HTMLElement) || page === currentPage) return
  currentPage = page
  const { head, section } = page.dataset
  applyHead(JSON.parse(head))
  for (const link of document.querySelectorAll('[data-nav]')) {
    if (link.getAttribute('data-nav') === section) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  mountIslands(main)
  for (const feed of page.querySelectorAll('[data-feed]')) {
    import('./lib/feed.js').then(({ mountFeed }) => {
      if (feed.isConnected && !feeds.has(feed)) feeds.set(feed, mountFeed(feed, htmx))
    }).catch(() => { /* The pagination anchors still work. */ })
  }
}

// Regular HTML links share the same path, including those rendered inside hx-disable.
// React Router handles its own Link/NavLink clicks before they reach the document.
document.addEventListener('click', event => {
  if (event.defaultPrevented || event.button !== 0 || event.ctrlKey || event.metaKey ||
      event.shiftKey || event.altKey || !(event.target instanceof Element)) return
  const link = event.target.closest('a[href]')
  if (!(link instanceof HTMLAnchorElement) || link.protocol !== location.protocol || link.origin !== location.origin ||
      (link.target && link.target !== '_self') || link.hasAttribute('download') ||
      link.closest('[hx-boost="false"]') || link.getAttribute('href').startsWith('#') ||
      (link.hash && link.pathname === location.pathname && link.search === location.search) ||
      /^\/(?:api|ws|assets|images)(?:\/|$)/.test(link.pathname) ||
      ['/favicon.svg', '/frontend-notices.txt'].includes(link.pathname)) return
  event.preventDefault()
  const headers = layout() ? { 'X-Layout': layout() } : {}
  htmx.ajax('GET', link.href, { source: main, target: main, push: 'true', headers })
    .catch(() => { /* HTMX reports errors and cancellations through afterRequest. */ })
})

document.addEventListener('htmx:beforeCleanupElement', event => {
  feeds.get(event.target)?.()
  if (event.target instanceof HTMLElement) disposeIsland(event.target)
})
document.addEventListener('htmx:configRequest', event => {
  const form = event.detail.elt
  if (form.matches('[data-auth-form]') && event.detail.verb === 'post') {
    event.detail.headers['X-CSRF-Token'] = form.elements.csrf.value
  }
})
document.addEventListener('htmx:beforeRequest', event => {
  if (event.target !== main) return
  restoring?.abort()
  error.hidden = true
  main.setAttribute('aria-busy', 'true')
})
document.addEventListener('htmx:afterRequest', event => {
  if (event.detail.elt !== main) return
  main.removeAttribute('aria-busy')
  if (event instanceof CustomEvent && event.detail.failed) error.hidden = false
})

// HTMX writes its history marker with replaceState. Keep the React Router index,
// key and location state when leaving a workspace or revisiting an inner route.
function restoreRouterEntry() {
  if (routerEntry?.htmx && routerEntry.idx != null) history.replaceState(routerEntry, '')
  routerEntry = undefined
}
document.addEventListener('htmx:beforeSwap', event => {
  const info = event.detail
  if (info.elt !== main && !info.elt.matches('[data-auth-form]')) return
  if (info.xhr.getResponseHeader('X-HTML-Error') === 'true') {
    info.shouldSwap = true
    info.isError = false
  }
  if (info.shouldSwap) {
    rememberScroll()
    routerEntry = history.state
  }
})
document.addEventListener('htmx:beforeHistoryUpdate', restoreRouterEntry)
document.addEventListener('htmx:afterSwap', event => {
  if (event.target !== main && event.target.id !== 'products-outlet') return
  enterPage(Boolean(restoring))
  syncPage()
  event.target.focus({ preventScroll: true })
})
// A newer Back/Forward action supersedes any previous click or slow history response.
window.addEventListener('popstate', event => {
  rememberScroll()
  routerEntry = event.state
  restoring?.abort()
  htmx.trigger(main, 'htmx:abort')
  error.hidden = true
}, { capture: true })

document.addEventListener('htmx:historyCacheHit', () => enterPage(true))
document.addEventListener('htmx:historyCacheMiss', event => {
  restoreRouterEntry()
  const host = main.querySelector('#app')
  const base = host?.dataset.base
  if (base && (location.pathname === base || location.pathname.startsWith(base + '/'))) {
    // Keep this root alive. BrowserRouter already listens for the same popstate.
    event.preventDefault()
    return
  }
  if (host) {
    disposeIsland(host)
    delete host.dataset.base
  }
  const { xhr } = event.detail
  if (layout()) xhr.setRequestHeader('X-Layout', layout())
  restoring = xhr
  main.setAttribute('aria-busy', 'true')
  xhr.addEventListener('loadend', () => {
    restoring = undefined
    main.removeAttribute('aria-busy')
  })
  xhr.addEventListener('error', () => location.reload())
})
document.addEventListener('htmx:historyCacheMissLoad', event => {
  const { xhr } = event.detail
  const destination = new URL(xhr.responseURL)
  if (destination.origin === location.origin && destination.pathname === '/login') {
    history.replaceState(history.state, '', destination)
  }
  if (xhr.getResponseHeader('HX-Retarget') === '#products-outlet') {
    event.detail.historyElt = main.querySelector('#products-outlet') ?? main
  }
})
document.addEventListener('htmx:historyRestore', event => {
  syncPage()
  if (event.detail.item) window.scrollTo(0, event.detail.item.scroll)
})
document.addEventListener('htmx:historyCacheMissLoadError', event => {
  const { xhr } = event.detail
  if (xhr.getResponseHeader('X-HTML-Error') === 'true') {
    htmx.swap(main, xhr.responseText, { swapStyle: 'innerHTML' }, { historyRequest: true })
    window.scrollTo(0, 0)
  } else location.reload()
})
syncPage()
