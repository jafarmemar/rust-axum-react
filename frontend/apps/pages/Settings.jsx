import { useEffect, useState } from 'react'

export default function Settings() {
  const [label, setLabel] = useState('')
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    const controller = new AbortController()
    fetch('/api/settings', { signal: controller.signal }).then(async response => {
      if (!response.ok) throw Error('Settings unavailable')
      const data = await response.json()
      if (typeof data.label !== 'string') throw Error('Invalid label')
      if (!controller.signal.aborted) setLabel(data.label)
    }).catch(() => { if (!controller.signal.aborted) setFailed(true) })
    return () => controller.abort()
  }, [])
  if (failed) return <p role="alert">Could not load settings. Reload to retry.</p>
  if (!label) return <p role="status">Loading settings…</p>
  return <section><h2>Site settings</h2><p>Product label · {label}</p>
    <p>Loaded from <code>/api/settings</code></p></section>
}
