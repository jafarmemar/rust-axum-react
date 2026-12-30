import { recoverScroll } from './scroll.js'

// Each section has one active sentinel and one in-flight request. Real links
// continue the catalogue after the DOM budget, or when JS is unavailable.
export function mountFeed(feed, htmx) {
  let link, observer, pending
  const max = Number(feed.dataset.maxBatches) || 3
  function watch() {
    observer?.disconnect()
    const recovering = recoverScroll()
    link = feed.querySelector('[data-more]')
    if (!link || feed.querySelectorAll('[data-batch-page]').length >= max) {
      link = null
      return
    }
    if (recovering) {
      void load()
      return
    }
    if ('IntersectionObserver' in window) {
      observer = new IntersectionObserver(entries => {
        if (entries.some(e => e.isIntersecting && e.target === link)) load()
      }, { rootMargin: '240px' })
      observer.observe(link)
    }
  }
  async function load() {
    if (!link?.isConnected || pending) return
    observer?.disconnect()
    const anchor = link
    anchor.setAttribute('aria-busy', 'true')
    anchor.textContent = 'Loading…'
    try {
      await htmx.ajax('GET', anchor.href, {
        source: anchor, target: anchor, swap: 'outerHTML', headers: { 'X-Batch': anchor.dataset.more },
      })
    } catch { /* Retry on the original anchor below. */ }
    if (!feed.isConnected) return
    pending = null
    if (anchor.isConnected) {
      anchor.removeAttribute('aria-busy')
      anchor.textContent = 'Retry loading more'
    } else watch()
  }
  function click(event) {
    if (link && link.contains(event.target) && !event.defaultPrevented && event.button === 0 &&
        !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
      event.preventDefault()
      void load()
    }
  }
  function track(event) { if (event.target === link) pending = event.detail.xhr }
  feed.addEventListener('htmx:beforeRequest', track)
  feed.addEventListener('click', click)
  watch()
  return () => {
    observer?.disconnect()
    pending?.abort()
    feed.removeEventListener('click', click)
    feed.removeEventListener('htmx:beforeRequest', track)
  }
}
