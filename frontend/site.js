import 'htmx.org'
import { applyHead } from './head.js'
import { mountIslands, disposeIsland } from './islands/index.js'

const main = document.querySelector('#content')
const error = document.querySelector('#navigation-error')

function syncPage() {
  const page = main.querySelector('[data-page]')
  if (!(page instanceof HTMLElement)) return
  const { head, section } = page.dataset
  applyHead(JSON.parse(head))
  for (const link of document.querySelectorAll('[data-nav]')) {
    if (link.getAttribute('data-nav') === section) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  mountIslands(main)
}

document.addEventListener('htmx:beforeCleanupElement', event => {
  if (event.target instanceof HTMLElement) disposeIsland(event.target)
})
document.addEventListener('htmx:beforeRequest', () => {
  error.hidden = true
  main.setAttribute('aria-busy', 'true')
})
document.addEventListener('htmx:afterRequest', event => {
  main.removeAttribute('aria-busy')
  if (event instanceof CustomEvent && event.detail.failed) error.hidden = false
})
document.addEventListener('htmx:afterSwap', event => {
  if (event.target !== main) return
  syncPage()
  main.focus({ preventScroll: true })
})
document.addEventListener('htmx:historyRestore', syncPage)
document.addEventListener('htmx:historyCacheMissLoadError', () => location.reload())
syncPage()
