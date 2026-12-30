import { createRoot } from 'react-dom/client'
import { Counter } from '../components/Counter.jsx'

export function mount(host) {
  const props = JSON.parse(host.dataset.props ?? '{}')
  if (!props || typeof props !== 'object' || !('initial' in props)
      || typeof props.initial !== 'number' || !Number.isInteger(props.initial)
      || props.initial < 1 || props.initial > 99) throw Error('Invalid quantity')
  const root = createRoot(host)
  root.render(<Counter initial={props.initial} />)
  return root
}
