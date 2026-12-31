// Run from the repository root after npm run build. All requests stay on loopback.
import assert from 'node:assert/strict'
import { execFile, spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { copyFileSync, mkdtempSync, rmdirSync, statSync, unlinkSync, writeFileSync } from 'node:fs'
import { Agent, get } from 'node:http'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { promisify } from 'node:util'
import { chromium } from '@playwright/test'
import config from '../config.json' with { type: 'json' }

const windows = process.platform === 'win32'
const source = process.env.BENCH_BIN || (windows ? 'build/rust-axum-react-x64.exe' : 'build/rust-axum-react-x86_64')
const dir = mkdtempSync('target/standalone-')
const file = join(dir, windows ? 'site.exe' : 'site')
const origin = `http://127.0.0.1:${config.port}`
const agent = new Agent({ keepAlive: true, maxSockets: 32 })
const fragment = { 'HX-Request': 'true' }
const round = value => Number(value.toFixed(3))
const run = promisify(execFile)

function request(path, headers = {}, cache) {
  return new Promise((resolve, reject) => {
    get(origin + path, { headers, agent, timeout: 5000 }, res => {
      res.on('error', reject).on('end', () => {
        if (res.statusCode !== 200 || (cache && res.headers['x-cache'] !== cache)) {
          reject(Error(`${path} ${res.statusCode} ${res.headers['x-cache']} expected ${cache}`))
        } else resolve()
      }).resume()
    }).on('error', reject).on('timeout', function () { this.destroy(Error('timeout')) })
  })
}

async function start() {
  const started = performance.now()
  const child = spawn(windows ? '.\\site.exe' : './site', {
    cwd: dir, windowsHide: true, env: { PATH: '', SystemRoot: process.env.SystemRoot },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  try {
    let log = ''
    for await (const chunk of child.stdout.iterator({ destroyOnReturn: false })) {
      log += chunk
      if (log.includes('listening')) break
    }
    assert.match(log, /listening/, 'Check the configured port is free')
    await request('/api/settings', {}, 'MISS')
    return { child, ms: round(performance.now() - started) }
  } catch (error) {
    child.kill()
    throw error
  }
}

async function stop(child) {
  agent.destroy()
  const exit = once(child, 'exit')
  child.kill()
  await exit
}

async function memory(pid, stage) {
  const { stdout } = windows
    ? await run('powershell.exe', ['-NoProfile', '-Command', `(Get-Process -Id ${pid}).WorkingSet64`], { windowsHide: true })
    : await run('ps', ['-o', 'rss=', '-p', String(pid)])
  console.log(stage, round(Number(stdout.trim()) / (windows ? 1048576 : 1024)), 'MiB RSS')
}

async function measure(name, path, headers, cache, concurrency = 1) {
  const iterations = concurrency === 1 ? 2500 : 16000
  const samples = []
  const start = performance.now()
  let index = 0
  await Promise.all(Array.from({ length: concurrency }, async () => {
    while (index < iterations) {
      const url = path(++index)
      const before = performance.now()
      await request(url, headers, cache)
      samples.push(performance.now() - before)
    }
  }))
  const elapsed = performance.now() - start
  samples.sort((a, b) => a - b)
  const percentile = p => round(samples[Math.floor(p * iterations)])
  console.log(name, { concurrency, iterations, p50ms: percentile(.5), p95ms: percentile(.95), p99ms: percentile(.99), rps: Math.round(iterations * 1000 / elapsed) })
}

function upgrade() {
  return new Promise((resolve, reject) => {
    const headers = {
      Connection: 'Upgrade', Upgrade: 'websocket', Origin: origin,
      'Sec-WebSocket-Key': randomBytes(16).toString('base64'), 'Sec-WebSocket-Version': '13',
    }
    get(origin + '/ws', { agent: false, headers }, res => reject(Error(`Upgrade ${res.statusCode}`)))
      .on('upgrade', (_res, socket) => resolve(socket)).on('error', reject)
  })
}

async function profile(child) {
  await memory(child.pid, 'Idle after first request')
  for (let pass = 1; pass <= 8; pass++) {
    const sockets = await Promise.all(Array.from({ length: 128 }, upgrade))
    await memory(child.pid, `128 sockets, pass ${pass}`)
    sockets.forEach(socket => socket.destroy())
    await sleep(500)
    await memory(child.pid, 'After disconnect')
  }
  for (let i = 0; i < 250; i++) await request('/about')
  await measure('JSON', () => '/api/products')
  await measure('SSR', () => '/about')
  await measure('Fragment', () => '/about', fragment)
  await measure('HTML miss', n => `/products/module-${n}`, {}, 'MISS')
  const product = () => '/products/module-1000000'
  await request(product(), {}, 'MISS')
  await measure('HTML hit', product, {}, 'HIT')
  await request('/api/settings')
  await measure('JSON hit', () => '/api/settings', {}, 'HIT')
  await measure('Concurrent JSON', () => '/api/products', {}, undefined, 32)
  for (let pass = 0; pass < 3; pass++) {
    let n = 10000 + pass * 50000
    const load = Promise.all(Array.from({ length: 32 }, async () => {
      for (let i = 0; i < 1250; i++) await request(`/products/module-${++n}`, {}, 'MISS')
    }))
    await Promise.all([load, memory(child.pid, 'During 40k unique products')])
    await sleep(800)
    await memory(child.pid, 'After 40k unique products')
  }
}

async function broadcastProfile(page) {
  const result = await page.evaluate(async count => {
    const sockets = Array.from({ length: count }, () => new WebSocket('/ws/public'))
    const recipients = new Map()
    const delivery = []
    let timer
    try {
      await new Promise((resolve, reject) => {
        timer = setTimeout(() => reject(Error('Public broadcast timeout')), 15000)
        sockets.forEach((socket, id) => {
          socket.onerror = () => reject(Error('Public socket failed'))
          socket.onmessage = ({ data }) => {
            const now = performance.now()
            if (!recipients.has(data)) recipients.set(data, { first: now, seen: new Set() })
            const { first, seen } = recipients.get(data)
            seen.add(id)
            if (seen.size === count) delivery.push(now - first)
            // Exclude the initial connection snapshot.
            if (delivery.length === 4) resolve()
          }
        })
      })
      return { subscribers: count, spreadMs: delivery.slice(1).map(ms => +ms.toFixed(2)) }
    } finally {
      clearTimeout(timer)
      for (const socket of sockets) socket.close()
    }
  }, 128)
  console.log('Public broadcast', result)
}

async function browserProfile() {
  const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL })
  try {
    console.log('Chrome', browser.version())
    let page
    for (const path of ['/', '/workspace', '/products/example-product']) {
      if (page) await page.close()
      page = await browser.newPage()
      await page.goto(origin + path)
      if (path !== '/') await page.locator('output').waitFor()
      const js = await page.evaluate(() => performance.getEntriesByType('resource')
        .filter(entry => entry.name.endsWith('.js'))
        .map(({ encodedBodySize, decodedBodySize, transferSize }) => ({ encodedBodySize, decodedBodySize, transferSize })))
      console.log(path, js)
      if (path === '/') await broadcastProfile(page)
    }
    const cdp = await page.context().newCDPSession(page)
    for (let i = 1; i <= 45; i++) {
      await page.getByText('All products').click()
      await page.locator('.card').filter({ hasText: 'Signal module' }).click()
      await page.locator('output').waitFor()
      if ([5, 25, 45].includes(i)) {
        await sleep(200)
        await cdp.send('HeapProfiler.collectGarbage')
        console.log('Round trips', i, await cdp.send('Memory.getDOMCounters'), (await cdp.send('Runtime.getHeapUsage')).usedSize)
      }
    }
  } finally { await browser.close() }
}

console.log(source, statSync(source).size, 'bytes')
copyFileSync(source, file)
const runtime = join(dir, 'config.json')
if (process.env.BENCH_WORKERS) {
  const workerThreads = Number(process.env.BENCH_WORKERS)
  console.log('workerThreads', workerThreads)
  writeFileSync(runtime, JSON.stringify({ port: config.port, workerThreads }))
}
try {
  const times = []
  for (let n = 1; n <= 7; n++) {
    const { child, ms } = await start()
    times.push(ms)
    try {
      if (n === 7) {
        console.log('Startup including HTTP (ms)', times)
        await profile(child)
        if (windows) {
          const { stdout } = await run('powershell.exe', ['-NoProfile', '-Command',
            `Get-Process -Id ${child.pid} | Format-List CPU, PeakWorkingSet64, WorkingSet64`], { windowsHide: true })
          console.log(stdout)
        }
        if (process.env.BENCH_HTTP_ONLY !== '1') await browserProfile()
      }
    } finally { await stop(child) }
  }
} finally {
  unlinkSync(file)
  if (process.env.BENCH_WORKERS) unlinkSync(runtime)
  rmdirSync(dir)
}
