import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'

function Echo() {
  const socket = useRef(null)
  const [state, setState] = useState('Connecting…')
  const [reply, setReply] = useState('')
  useEffect(() => {
    const ws = new WebSocket('/ws')
    socket.current = ws
    ws.onopen = () => setState('Connected')
    ws.onmessage = event => setReply(event.data)
    ws.onclose = () => setState('Disconnected. Reload the page to reconnect.')
    return () => {
      ws.onopen = ws.onmessage = ws.onclose = null
      ws.close()
    }
  }, [])
  return <form onSubmit={event => {
    event.preventDefault()
    const value = new FormData(event.currentTarget).get('message')
    if (socket.current?.readyState === WebSocket.OPEN && typeof value === 'string') {
      socket.current.send(value)
    }
  }}>
    <p role="status">{state}</p>
    <label className="mb-5 grid gap-2.5 font-bold">Message
      <input className="min-w-0 rounded-lg border border-line p-3.5" name="message" required maxLength={256} defaultValue="Hello, Axum!" />
    </label>
    <button className="button" disabled={state !== 'Connected'}>Send</button>
    {reply && <p>Server reply <output className="wrap-anywhere text-accent">{reply}</output></p>}
  </form>
}

export function mount(host) {
  const root = createRoot(host)
  root.render(<Echo />)
  return root
}
