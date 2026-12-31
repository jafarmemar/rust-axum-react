import { useCallback, useEffect, useRef, useState } from 'react'
import { Link, useSearchParams } from 'react-router'
import { Image } from '../../components/Image.jsx'
import { recoverScroll } from '../../lib/scroll.js'

export default function Catalogue() {
  const [query] = useSearchParams()
  const offset = Number(query.get('offset'))
  if (!Number.isSafeInteger(offset) || offset < 0 || offset > 1000000) {
    return <p role="alert">Invalid position. <Link to="/catalogue">Start again</Link></p>
  }
  return <ProductFeed key={offset} start={offset} batch={12} />
}

function ProductFeed({ start, batch }) {
  const [items, setItems] = useState([])
  const [state, setState] = useState('idle')
  const [automatic, setAutomatic] = useState(false)
  const pending = useRef(null)
  const more = useRef(null)
  const offset = start + items.length
  const load = useCallback(async () => {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setState('loading')
    try {
      const result = await fetch(`/api/products?offset=${offset}&limit=${batch}`, { signal: controller.signal })
      if (!result.ok) throw Error()
      const rows = await result.json()
      if (!Array.isArray(rows) || rows.length > batch) throw Error()
      if (controller.signal.aborted) return
      setItems(previous => [...previous, ...rows])
      setState(rows.length < batch || offset + rows.length > 1000000 ? 'done' : 'idle')
    } catch {
      if (!controller.signal.aborted) setState('error')
    } finally {
      if (pending.current === controller) pending.current = null
    }
  }, [offset, batch])

  useEffect(() => {
    if (state === 'idle' && (!items.length || (recoverScroll() && items.length < batch * 3))) void load()
  }, [load, items.length, state, batch])
  useEffect(() => () => pending.current?.abort(), [])
  useEffect(() => {
    if (!automatic || state !== 'idle' || !more.current || !('IntersectionObserver' in window)) return
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) void load()
    }, { rootMargin: '200px' })
    observer.observe(more.current)
    return () => observer.disconnect()
  }, [automatic, state, load])

  function cancel() {
    pending.current?.abort()
    pending.current = null
    setState('cancelled')
  }

  return <section>
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h2>Product catalogue</h2>
      <label className="flex gap-2 text-sm"><input type="checkbox" checked={automatic}
        onChange={event => setAutomatic(event.target.checked)} />Load as I scroll</label>
    </div>
    <div className="my-6 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
      {items.map(item => <a className="card" href={`/products/${item.slug}`} key={item.number}>
        <Image src={`/images/module/${item.number}`} width={640} height={400}
          className="mb-3 w-full rounded-lg" alt={item.name} />
        {item.name}
      </a>)}
    </div>
    {state === 'loading' ? <div role="status">Loading… <button className="text-link" onClick={cancel}>Cancel</button></div>
      : state === 'done' ? <p>End of catalogue</p>
      : items.length >= batch * 3 ? <Link className="button" to={`?offset=${offset}`}>Next group</Link>
      : <button className="button" ref={more} onClick={load}>{state === 'error' ? 'Retry' : 'Load more'}</button>}
    {state === 'error' && <p role="alert">Could not load products.</p>}
  </section>
}
