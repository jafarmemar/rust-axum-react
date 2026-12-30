import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, NavLink, Route, Routes, Link, useLocation } from 'react-router'
import { Counter } from '../components/Counter.jsx'
import { applyHead } from '../head.js'

function Settings() {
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

function Workspace({ admin }) {
  const { pathname } = useLocation()
  useEffect(() => {
    const page = pages[pathname] ?? { title: 'Page not found' }
    const title = page.title ? `${page.title} · ${defaults.title}` : defaults.title
    const canonical = location.origin + location.pathname
    const names = { ...defaults.names, ...page.names }
    const properties = {
      ...defaults.properties, 'og:title': title, 'og:description': names.description,
      'og:url': canonical, ...page.properties,
    }
    applyHead({ ...defaults, ...page, title, canonical, names, properties })
  }, [pathname])
  const title = admin ? 'Admin' : 'Account'
  const other = admin ? 'account' : 'admin'
  return <div className="wrap detail">
    <div className="eyebrow">React Router · /{title.toLowerCase()}/*</div>
    <h1>{title} workspace</h1>
    <nav className="tabs mb-5" aria-label="Workspace">
      <NavLink end to="/">Overview</NavLink>
      <NavLink to="/settings">Settings</NavLink>
    </nav>
    <div className="panel">
      <Routes>
        <Route index element={<section><h2>{admin ? 'Stock preview' : 'Saved quantity'}</h2>
          <p>Try the same counter used on the product page. Changes stay in this view.</p>
          <Counter initial={admin ? 3 : 1} /></section>} />
        <Route path="settings" element={<Settings />} />
        <Route path="*" element={<p>Page not found. <Link to="/">Return to overview</Link></p>} />
      </Routes>
    </div>
    <a className="text-link" href={`/${other}`}>Switch to {other} ↗</a>
  </div>
}

const host = document.querySelector('#app')
const base = host.dataset.base
const defaults = JSON.parse(host.dataset.head)
const pages = {
  '/': {},
  '/settings': { title: 'Settings', names: { description: 'View the public product label.' } },
}
createRoot(host).render(<BrowserRouter basename={base}>
  <Workspace admin={base === '/admin'} />
</BrowserRouter>)
