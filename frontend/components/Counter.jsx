import { useState } from 'react'

export function Counter({ initial }) {
  const [count, setCount] = useState(initial)
  const control = 'size-12 bg-mint text-accent text-2xl enabled:hover:bg-emerald-100 focus-visible:-outline-offset-4'
  return <div className="inline-flex items-center overflow-hidden rounded-lg border border-line" role="group" aria-label="Quantity">
    <button className={control} aria-label="Decrease" disabled={count <= 1} onClick={() => setCount(n => n - 1)}>−</button>
    <output className="w-14 text-center font-bold" aria-label="Quantity">{count}</output>
    <button className={control} aria-label="Increase" disabled={count >= 99} onClick={() => setCount(n => n + 1)}>+</button>
  </div>
}
