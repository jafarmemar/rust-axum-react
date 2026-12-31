import { lazy, Suspense, useLayoutEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, NavLink, Route, Routes, Link, Outlet, useLocation, useNavigationType } from 'react-router'
import { Counter } from '../components/Counter.jsx'
import Settings from './pages/Settings.jsx'
import { applyHead } from '../lib/head.js'
import { rememberScroll, enterPage } from '../lib/scroll.js'

const Catalogue = lazy(() => import('./pages/Catalogue.jsx'))
const Files = lazy(() => import('./pages/Files.jsx'))
const Session = lazy(() => import('../components/Session.jsx'))

function Workspace({ admin, defaults, account }) {
  const [compact, setCompact] = useState(false)
  const route = useLocation()
  const action = useNavigationType()
  useLayoutEffect(() => {
    enterPage(action === 'POP')
    // A history jump can land on this entry while a different page owns #content.
    if (!history.state?.htmx) history.replaceState({ ...history.state, htmx: true }, '')
    const pathname = route.pathname.replace(/\/+$/, '') || '/'
    const page = pages[pathname] ?? { title: 'Page not found' }
    const title = page.title ? `${page.title} · ${defaults.title}` : defaults.title
    const canonical = location.origin + location.pathname + (pathname === '/catalogue' ? route.search : '')
    const names = { ...defaults.names, ...page.names }
    const properties = {
      ...defaults.properties, 'og:title': title, 'og:description': names.description,
      'og:url': canonical, ...page.properties,
    }
    applyHead({ ...defaults, ...page, title, canonical, names, properties })
  }, [route, action, defaults])
  const other = admin ? 'account' : 'admin'
  return <div onClickCapture={event => {
    if (event.target.closest('a')) rememberScroll()
  }}>
    <nav className="tabs mb-5 flex-wrap" aria-label="Workspace">
      <NavLink end to="/">Overview</NavLink>
      <NavLink to="/settings">Settings</NavLink>
      <NavLink to="/catalogue">Catalogue</NavLink>
      <NavLink to="/files">Files</NavLink>
      <button className="text-sm text-accent" aria-pressed={compact} onClick={() => setCompact(c => !c)}>Compact view</button>
    </nav>
    <div className={compact ? 'panel p-4' : 'panel'}>
      <Suspense fallback={<p role="status">Loading…</p>}><Outlet /></Suspense>
    </div>
    {account && <div className="flex flex-wrap items-center justify-between gap-4">
      {account.permissions.includes(other + '.access') &&
        <a className="text-link" href={`/${other}`}>Switch to {other} ↗</a>}
      <Suspense fallback={null}><Session account={account} admin={admin} /></Suspense>
    </div>}
  </div>
}

const pages = {
  '/': {},
  '/settings': { title: 'Settings', names: { description: 'View the public product label.' } },
  '/catalogue': { title: 'Catalogue' },
  '/files': { title: 'File transfers' },
}

export function mount(host) {
  const base = host.dataset.base
  const defaults = JSON.parse(host.closest('[data-page]').dataset.head)
  const root = createRoot(host)
  const admin = base === '/admin'
  const account = JSON.parse(host.dataset.account)
  root.render(<BrowserRouter basename={base}>
    <Routes>
      <Route element={<Workspace admin={admin} defaults={defaults} account={account} />}>
        <Route index element={<section><h2>{admin ? 'Stock preview' : 'Saved quantity'}</h2>
          <p>Try the same counter used on the product page. Changes stay in this view.</p>
          <Counter initial={admin ? 3 : 1} /></section>} />
        <Route path="settings" element={<Settings />} />
        <Route path="catalogue" element={<Catalogue />} />
        <Route path="files" element={<Files />} />
        <Route path="*" element={<p role="alert">Page not found. <Link to="/">Return to overview</Link></p>} />
      </Route>
    </Routes>
  </BrowserRouter>)
  return root
}
