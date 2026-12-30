// Keep only offsets, never snapshots of live islands or credentials.
const positions = new Map()
let activePath = location.href
let target
history.scrollRestoration = 'manual'

export function rememberScroll() {
  positions.delete(activePath)
  positions.set(activePath, window.scrollY)
  if (positions.size > 24) positions.delete(positions.keys().next().value)
}

export function enterPage(restore = false) {
  if (restore && activePath === location.href) return
  activePath = location.href
  target = restore ? positions.get(activePath) : undefined
  window.scrollTo(0, target ?? 0)
}

// An earlier visit may have grown beyond one batch. Recover enough content
// for that position within the same DOM budget as ordinary scrolling.
export function recoverScroll() {
  if (target == null) return false
  window.scrollTo(0, target)
  if (window.scrollY + 1 < target) return true
  target = undefined
  return false
}
