import { useState } from 'react'
import { createRoot } from 'react-dom/client'

function Note() {
  const [text, setText] = useState('')
  return <label className="grid gap-2 text-sm font-bold">Catalogue note
    <textarea className="rounded border border-line p-2 font-normal" rows="3" maxLength="160"
      value={text} onChange={event => setText(event.target.value)} />
    <span className="font-medium text-muted">Clears when you leave the catalogue.</span>
  </label>
}

export function mount(host) {
  const root = createRoot(host)
  root.render(<Note />)
  return root
}
