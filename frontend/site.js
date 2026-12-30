import htmx from 'htmx.org'
import { applyHead } from './head.js'
import { mountIslands, disposeIsland } from './islands/index.js'

const main = document.querySelector('#content')
const error = document.querySelector('#navigation-error')
let currentPage
let restoring
let routerEntry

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
      /^\/(?:api|ws|assets)(?:\/|$)/.test(link.pathname) ||
      ['/favicon.svg', '/frontend-notices.txt'].includes(link.pathname)) return
  event.preventDefault()
  htmx.ajax('GET', link.href, { source: main, target: main, push: 'true' })
    .catch(() => { /* HTMX reports errors and cancellations through afterRequest. */ })
})

document.addEventListener('htmx:beforeCleanupElement', event => {
  if (event.target instanceof HTMLElement) disposeIsland(event.target)
})
document.addEventListener('htmx:beforeRequest', () => {
  restoring?.abort()
  error.hidden = true
  main.setAttribute('aria-busy', 'true')
})
document.addEventListener('htmx:afterRequest', event => {
  main.removeAttribute('aria-busy')
  if (event instanceof CustomEvent && event.detail.failed) error.hidden = false
})

// HTMX writes its history marker with replaceState. Keep the React Router index,
// key and location state when leaving a workspace or revisiting an inner route.
function restoreRouterEntry() {
  if (routerEntry?.htmx && routerEntry.idx != null) history.replaceState(routerEntry, '')
  routerEntry = undefined
}
document.addEventListener('htmx:beforeSwap', () => { routerEntry = history.state })
document.addEventListener('htmx:beforeHistoryUpdate', restoreRouterEntry)
document.addEventListener('htmx:afterSwap', event => {
  if (event.target !== main) return
  syncPage()
  main.focus({ preventScroll: true })
})
// A newer Back/Forward action supersedes any previous click or slow history response.
window.addEventListener('popstate', event => {
  routerEntry = event.state
  restoring?.abort()
  htmx.trigger(main, 'htmx:abort')
  error.hidden = true
}, { capture: true })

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
  restoring = xhr
  main.setAttribute('aria-busy', 'true')
  xhr.addEventListener('loadend', () => {
    restoring = undefined
    main.removeAttribute('aria-busy')
  })
  xhr.addEventListener('error', () => location.reload())
})
document.addEventListener('htmx:historyRestore', syncPage)
document.addEventListener('htmx:historyCacheMissLoadError', () => location.reload())
syncPage()
