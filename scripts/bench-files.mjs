// Run from the checkout after packaging. Uses only loopback and a new private directory.
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { mkdirSync, mkdtempSync, readdirSync, rmdirSync, unlinkSync } from 'node:fs'
import { request } from 'node:http'
import { createServer } from 'node:net'
import { resolve, join } from 'node:path'
import { pipeline } from 'node:stream/promises'
import { setTimeout as sleep } from 'node:timers/promises'
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads'

// Keep file hashing and client backpressure out of the HTTP latency sampler.
if (!isMainThread) {
  let running = true
  parentPort.once('message', () => { running = false })
  async function probe(path) {
    const ms = []
    do {
      const t = performance.now()
      const req = request({ host: '127.0.0.1', port: workerData, path })
      const response = once(req, 'response')
      req.end()
      const [res] = await response
      assert.equal(res.statusCode, 200)
      res.resume()
      await once(res, 'end')
      ms.push(performance.now() - t)
      await sleep(10)
    } while (running)
    ms.sort((a, b) => a - b)
    return { path, count: ms.length, p50_95_99: [0.50, 0.95, 0.99].map(p => +ms[Math.floor(p * ms.length)].toFixed(3)) }
  }
  parentPort.postMessage(await Promise.all([probe('/api/settings'), probe('/about')]))
  process.exit(0)
}

const windows = process.platform === 'win32'
const exe = resolve(process.env.BENCH_BIN || (windows ? 'build/rust-axum-react-x64.exe' : 'build/rust-axum-react-x86_64'))
const mib = 1024 ** 2
const sizes = process.argv.slice(2).map(Number)
if (!sizes.length) sizes.push(256)
const tmp = mkdtempSync(resolve('target/file-bench-'))
const root = join(tmp, 'data')
mkdirSync(root)
const token = randomBytes(32).toString('hex')
const block = randomBytes(256 * 1024)
const listener = createServer().listen(0, '127.0.0.1')
await once(listener, 'listening')
const { port } = listener.address()
listener.close()
await once(listener, 'close')
const child = spawn(exe, ['--port', String(port)], { cwd: tmp, windowsHide: true,
  env: { FILE_ROOT: root, FILE_TOKEN: token, FILE_BUFFER_KIB: process.env.FILE_BUFFER_KIB || '64', SystemRoot: process.env.SystemRoot },
  stdio: ['ignore', 'pipe', 'inherit'] })
const exit = once(child, 'exit')
const path = '/api/files'
function open(method, url, headers = {}) {
  const req = request({ host: '127.0.0.1', port, path: url, method, headers: { authorization: 'Bearer ' + token, ...headers } })
  const response = once(req, 'response').then(([res]) => res)
  return { req, response }
}
async function small(method, url, headers = {}, data = '') {
  const { req, response } = open(method, url, headers)
  req.end(data)
  const res = await response
  let body = ''
  for await (const chunk of res) {
    assert(body.length + chunk.length < 65536)
    body += chunk
  }
  return { status: res.statusCode, headers: res.headers, body }
}
function resources() {
  if (!windows) return
  const result = execFileSync('powershell.exe', ['-NoProfile', '-Command',
    `Get-Process -Id ${child.pid} | Select-Object CPU,PeakWorkingSet64,WorkingSet64 | ConvertTo-Json -Compress`], { windowsHide: true })
  const stats = JSON.parse(result)
  console.log({ cpuSeconds: stats.CPU, rssMiB: +(stats.WorkingSet64 / mib).toFixed(2), peakMiB: +(stats.PeakWorkingSet64 / mib).toFixed(2) })
}
async function upload(size, multipart = false) {
  const hash = createHash('sha256')
  const start = performance.now()
  const { req, response } = open('POST', path, multipart
    ? { 'content-type': 'multipart/form-data; boundary=BENCH' } : { 'content-length': size * mib })
  async function* source() {
    if (multipart) yield Buffer.from('--BENCH\r\nContent-Disposition: form-data; name="files"; filename="data.bin"\r\n\r\n')
    for (let i = 0; i < size * 4; i++) {
      hash.update(block)
      yield block
    }
    if (multipart) yield Buffer.from('\r\n--BENCH--\r\n')
  }
  await pipeline(source(), req)
  const res = await response
  assert.equal(res.statusCode, 201)
  let body = ''
  for await (const chunk of res) body += chunk
  const [file] = JSON.parse(body)
  assert.equal(file.size, size * mib)
  console.log(multipart ? 'multipart' : 'raw', size, 'MiB', Math.round(size * 1000 / (performance.now() - start)), 'MiB/s')
  return { url: path + '/' + file.id, digest: hash.digest('hex'), size }
}
async function download({ url, digest, size }, resume = false) {
  const start = performance.now()
  const hash = createHash('sha256')
  const head = await small('HEAD', url)
  assert.equal(+head.headers['content-length'], size * mib)
  for (const range of resume ? ['bytes=0-65534', 'bytes=65535-'] : [null]) {
    const { req, response } = open('GET', url, range ? { range, 'if-range': head.headers.etag } : {})
    req.end()
    const res = await response
    assert.equal(res.statusCode, range ? 206 : 200)
    for await (const chunk of res) hash.update(chunk)
  }
  assert.equal(hash.digest('hex'), digest)
  console.log(resume ? 'resumed' : 'download', size, 'MiB', Math.round(size * 1000 / (performance.now() - start)), 'MiB/s, SHA-256 OK')
}
async function checkLimits() {
  const held = []
  for (let i = 0; i < 4; i++) {
    const { req, response } = open('POST', path)
    response.catch(() => {})
    req.on('error', () => {})
    req.write(block)
    held.push(req)
  }
  for (let i = 0; i < 100 && readdirSync(root).length < 4; i++) await sleep(20)
  assert.equal(readdirSync(root).length, 4)
  const busy = await small('POST', path)
  assert.equal(busy.status, 429)
  assert(busy.headers['retry-after'])
  for (const req of held) req.destroy()
  for (let i = 0; i < 100 && readdirSync(root).length; i++) await sleep(20)
  assert.deepEqual(readdirSync(root), [])
  console.log('4 slow uploads, 429 and disconnect cleanup OK')
}
async function transfer(size) {
  assert(Number.isInteger(size) && size > 0 && size <= 3072)
  const a = await upload(size)
  await download(a, true)
  const sampler = new Worker(import.meta.filename, { workerData: port })
  const probes = once(sampler, 'message')
  const [b] = await Promise.all([upload(size, true), download(a)]).finally(() => sampler.postMessage('stop'))
  console.log('Concurrent latency in ms', (await probes)[0])
  await download(b)
  const cancel = open('GET', a.url)
  cancel.req.end()
  const res = await cancel.response
  await once(res, 'data')
  res.pause()
  await sleep(150)
  res.destroy()
  await sleep(100)
  console.log('Paused download cancelled')
  for (const file of [a,b]) assert.equal((await small('DELETE', file.url)).status, 204)
  assert.deepEqual(readdirSync(root), [])
  resources()
}
try {
  let log = ''
  for await (const chunk of child.stdout.iterator({ destroyOnReturn: false })) {
    log += chunk
    if (log.includes('listening')) break
  }
  assert.match(log, /listening/)
  console.log('Buffer KiB', process.env.FILE_BUFFER_KIB || 64)
  resources()
  await checkLimits()
  for (const size of sizes) await transfer(size)
} finally {
  child.kill()
  await exit
  for (const name of readdirSync(root)) unlinkSync(join(root, name))
  rmdirSync(root)
  rmdirSync(tmp)
}
