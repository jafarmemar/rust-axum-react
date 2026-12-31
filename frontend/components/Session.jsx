import { useEffect, useRef, useState } from 'react'

export default function Session({ account, admin }) {
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const pending = useRef()
  useEffect(() => {
    const controller = new AbortController()
    async function check() {
      if (document.hidden || pending.current) return
      try {
        const response = await fetch('/api/auth/me', { signal: controller.signal, credentials: 'same-origin' })
        if (response.status === 401) return window.dispatchEvent(new Event('strata:logout'))
        if (!response.ok) throw Error()
        const current = await response.json()
        if (current.sessionId !== account.sessionId ||
            !current.permissions.includes(admin ? 'admin.access' : 'account.access')) location.reload()
      } catch {
        if (!controller.signal.aborted) setMessage('Could not verify session.')
      }
    }
    const timer = setTimeout(check, Math.max(0, account.expiresAt * 1000 - Date.now() + 500))
    document.addEventListener('visibilitychange', check)
    return () => {
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', check)
      controller.abort()
      pending.current?.abort()
    }
  }, [account, admin])

  async function logout() {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setBusy(true)
    try {
      const result = await fetch('/api/auth/logout', {
        method: 'POST', credentials: 'same-origin', headers: { 'X-CSRF-Token': account.csrf }, signal: controller.signal,
      })
      if (result.status === 401 || result.ok) window.dispatchEvent(new Event('strata:logout'))
      else setMessage('Could not sign out. Refresh and retry.')
    } catch {
      if (!controller.signal.aborted) setMessage('Could not reach the server.')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }
  return <div className="flex flex-wrap items-center gap-4 text-sm">
    <a className="text-link break-all" href="/profile">{account.username}</a>
    <button className="button secondary" disabled={busy} onClick={logout}>Sign out</button>
    {message && <span role="alert">{message}</span>}
  </div>
}
