import { useCallback, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'

function useStream(path, receive) {
  const socket = useRef(null)
  const [disconnected, setDisconnected] = useState(false)
  useEffect(() => {
    const ws = new WebSocket(path)
    socket.current = ws
    ws.onmessage = event => {
      const value = Number(event.data)
      if (Number.isSafeInteger(value) && value >= 0) receive(value)
    }
    ws.onclose = () => setDisconnected(true)
    return () => {
      ws.onmessage = ws.onclose = null
      ws.close()
    }
  }, [path, receive])
  return { socket, disconnected }
}

function money(cents) {
  return cents == null ? '—' : '$' + (cents / 100).toFixed(2)
}

function Chart({ prices }) {
  // The demo feed stays between 12,400 and 12,600 cents.
  const points = prices.map((price, i) => `${310 - (prices.length - i - 1) * 10},${8 + (12600 - price) * .32}`)
  return <svg viewBox="0 0 310 80" className="my-4 w-full text-accent" aria-hidden="true">
    <path d="M0 10H310M0 40H310M0 70H310" stroke="#baddd4" strokeDasharray="3 4" />
    <polyline points={points.join(' ')} fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinejoin="round" />
  </svg>
}

function Live() {
  const [prices, setPrices] = useState([])
  const [quantity, setQuantity] = useState(null)
  const price = prices.at(-1)
  const appendPrice = useCallback(value => {
    setPrices(previous => [...previous.slice(-31), value])
  }, [])
  const feed = useStream('/ws/public', appendPrice)
  const personal = useStream('/ws/private', setQuantity)
  function change(command) {
    const socket = personal.socket.current
    if (socket?.readyState === WebSocket.OPEN) socket.send(command)
  }
  const disabled = personal.disconnected || quantity == null
  const control = 'size-11 rounded-lg border border-line bg-white text-xl font-bold hover:border-accent'
  return <>
    <section className="flex flex-col rounded-2xl border border-[#c7e9df] bg-mint p-6 md:p-8">
      <div className="eyebrow">Public · Simulated</div>
      <h2 className="mt-3">Signal module</h2>
      <div className="mt-6 text-4xl font-extrabold tabular-nums" data-price>{money(price)}</div>
      <Chart prices={prices} />
      <code className="mt-auto">/ws/public</code>
      {feed.disconnected && <p role="alert">Price feed disconnected. Reload to reconnect.</p>}
    </section>
    <section className="flex flex-col rounded-2xl border border-line bg-white p-6 md:p-8">
      <div className="eyebrow">Private · This session</div>
      <h2 className="mt-3">My quantity</h2>
      <div className="mt-6 flex items-center gap-4">
        <button className={control} disabled={disabled || quantity === 0} onClick={() => change('-1')} aria-label="Remove one">−</button>
        <output className="min-w-16 text-center text-3xl font-extrabold tabular-nums" aria-label="My quantity">{quantity ?? '—'}</output>
        <button className={control} disabled={disabled || quantity === 9999} onClick={() => change('+1')} aria-label="Add one">+</button>
      </div>
      <div className="my-6 flex flex-wrap justify-between gap-2 border-t border-line pt-5 font-semibold text-muted">
        <span>Simulated total</span><strong className="text-ink tabular-nums">{money(quantity == null || price == null ? null : price * quantity)}</strong>
      </div>
      <code className="mt-auto">/ws/private</code>
      {personal.disconnected && <p role="alert">Session ended. Reload to reconnect.</p>}
    </section>
  </>
}

export function mount(host) {
  const root = createRoot(host)
  root.render(<Live />)
  return root
}
