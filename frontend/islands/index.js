// Keep React itself out of the eager module graph.
const registry = {
  counter: () => import('./counter.jsx'),
  echo: () => import('./echo.jsx'),
  live: () => import('./live.jsx'),
  note: () => import('./note.jsx'),
  workspace: () => import('../apps/main.jsx'),
}
const mounted = new WeakMap()

export function disposeIsland(host) {
  const handle = mounted.get(host)
  if (!handle) return
  mounted.delete(host)
  handle.cancel?.()
  handle.root?.unmount()
}

export function mountIslands(container) {
  for (const host of container.querySelectorAll('[data-island]')) {
    if (!(host instanceof HTMLElement) || mounted.has(host)) continue
    const name = host.dataset.island ?? ''
    const load = Object.hasOwn(registry, name) && registry[name]
    if (!load) continue
    const handle = {}
    mounted.set(host, handle)
    const start = async () => {
      try {
        const { mount } = await load()
        if (host.isConnected && mounted.get(host) === handle) handle.root = mount(host)
      } catch {
        if (mounted.get(host) === handle) {
          host.textContent = 'Could not load this view. Reload to retry.'
          host.setAttribute('role', 'alert')
        }
      }
    }
    if (host.dataset.when === 'visible' && 'IntersectionObserver' in window) {
      const observer = new IntersectionObserver(entries => {
        if (entries.some(entry => entry.isIntersecting)) {
          observer.disconnect()
          void start()
        }
      })
      observer.observe(host)
      handle.cancel = () => observer.disconnect()
    } else if (host.dataset.when === 'idle' && 'requestIdleCallback' in window) {
      const id = requestIdleCallback(() => void start(), { timeout: 1500 })
      handle.cancel = () => cancelIdleCallback(id)
    } else {
      void start()
    }
  }
}
