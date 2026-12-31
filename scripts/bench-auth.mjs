// Compare identical loopback requests with and without optional route groups.
// Use a private copy and transient accounts. No existing server or DB is touched.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { copyFileSync, mkdirSync, mkdtempSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { join, resolve } from 'node:path'

const win = process.platform === 'win32'
const source = process.env.BENCH_BIN || (win ? 'build/rust-axum-react-x64.exe' : 'build/rust-axum-react-x86_64')
mkdirSync('target', { recursive: true })
const dir = mkdtempSync(resolve('target/auth-bench-'))
const binary = join(dir, win ? 'app.exe' : 'app')
const config = join(dir, 'config.json')
const password = randomBytes(24).toString('hex')
const options = { windowsHide: true }
const round = value => Number(value.toFixed(3))

function sample(pid) {
  if (!win) return execFileSync('ps', ['-o', 'rss=,time=', '-p', String(pid)]).toString().trim()
  const cmd = `Get-Process -Id ${pid} | Select-Object WorkingSet64,PeakWorkingSet64,CPU | ConvertTo-Json`
  const p = JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-Command', cmd], options))
  return { rssMiB: round(p.WorkingSet64 / 2 ** 20), peakMiB: round(p.PeakWorkingSet64 / 2 ** 20), cpuSec: p.CPU }
}

async function measure(label, count, parallel, operation) {
  const values = []
  const start = performance.now()
  await Promise.all(Array.from({ length: parallel }, async () => {
    for (let i = 0; i < count; i++) {
      const t = performance.now()
      await operation()
      values.push(performance.now() - t)
    }
  }))
  const elapsed = performance.now() - start
  values.sort((a, b) => a - b)
  const ms = [0.5, 0.95, 0.99].map(p => round(values[Math.floor(p * values.length)]))
  console.log(label, { n: values.length, parallel, ms, rps: Math.round(values.length * 1000 / elapsed) })
}

async function run(authentication) {
  const probe = createServer().listen(0, '127.0.0.1')
  await once(probe, 'listening')
  const { port } = probe.address()
  probe.close()
  await once(probe, 'close')
  const origin = `http://127.0.0.1:${port}`
  writeFileSync(config, JSON.stringify({ port, authentication, html: false, webSockets: false, workerThreads: 4 }))
  const env = { SystemRoot: process.env.SystemRoot, PATH: '' }
  if (authentication) {
    const passwordHash = execFileSync(binary, ['--hash-password'], { ...options, input: password }).toString().trim()
    env.AUTH_USERS = JSON.stringify([{ username: 'operator', roles: ['Admin'], passwordHash }])
  }
  const child = spawn(binary, { ...options, env, cwd: dir, stdio: ['ignore', 'pipe', 'inherit'] })
  const done = once(child, 'exit')
  try {
    let output = ''
    for await (const data of child.stdout.iterator({ destroyOnReturn: false })) {
      output += data
      if (output.includes('listening')) break
    }
    assert(output.includes('listening'))
    const call = async (path, headers = {}) => {
      const r = await fetch(origin + path, { headers })
      assert.equal(r.status, 200)
      await r.arrayBuffer()
    }
    await call('/api/products')
    console.log({ authentication, idle: sample(child.pid) })
    // Warm up the client's fetch implementation and all sixteen connections.
    const publicRequest = () => call('/api/products')
    await Promise.all(Array.from({ length: 16 }, async () => {
      for (let i = 0; i < 100; i++) await publicRequest()
    }))
    await measure('public', 1000, 16, publicRequest)
    if (authentication) {
      let cookie
      await measure('login', 10, 1, async () => {
        const challenge = await fetch(origin + '/api/auth/csrf')
        const { csrf } = await challenge.json()
        const seed = challenge.headers.getSetCookie()[0].split(';')[0]
        const response = await fetch(origin + '/api/auth/login', {
          method: 'POST', headers: { Origin: origin, Cookie: cookie ? cookie + '; ' + seed : seed,
            'X-CSRF-Token': csrf, 'Content-Type': 'application/json' },
          body: JSON.stringify({ username: 'operator', password }),
        })
        assert.equal(response.status, 200)
        cookie = response.headers.getSetCookie()[0].split(';')[0]
        await response.arrayBuffer()
      })
      const headers = { Cookie: cookie }
      await measure('identity', 1000, 1, () => call('/api/auth/me', headers))
      await measure('identity', 150, 16, () => call('/api/auth/me', headers))
    }
    console.log({ after: sample(child.pid) })
  } finally {
    child.kill()
    await done
  }
}

copyFileSync(source, binary)
try {
  // Repeat in reverse order to expose drift between runs.
  for (const enabled of [false, true, true, false]) await run(enabled)
} finally {
  unlinkSync(binary)
  unlinkSync(config)
  rmdirSync(dir)
}
