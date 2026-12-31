// Isolate the opt-in PostgreSQL test from existing services and developer databases.
import { execFileSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync, unlinkSync } from 'node:fs'
import { createServer } from 'node:net'
import { dirname, join } from 'node:path'

const probe = createServer()
await new Promise((resolve, reject) => probe.once('error', reject).listen(0, '127.0.0.1', resolve))
const { port } = probe.address()
await new Promise(resolve => probe.close(resolve))

mkdirSync('target', { recursive: true })
const root = realpathSync('target')
const dir = mkdtempSync(join(root, 'test-pg-'))
const data = join(dir, 'data')
const pwfile = join(dir, 'pwfile')
const password = randomBytes(24).toString('hex')
const options = { windowsHide: true, stdio: 'inherit' }
let running = false
try {
  writeFileSync(pwfile, password + '\n', { mode: 0o600 })
  execFileSync('initdb', ['-D', data, '-U', 'testdb', '-A', 'scram-sha-256', '--pwfile=' + pwfile, '-E', 'UTF8', '--locale=C'], options)
  unlinkSync(pwfile)
  const stats = process.env.TEST_QUERY_COUNTS === '1' ? ' -c shared_preload_libraries=pg_stat_statements' : ''
  execFileSync('pg_ctl', ['-D', data, '-l', join(dir, 'server.log'), '-o', `-h 127.0.0.1 -p ${port}${stats}`, '-w', 'start'], options)
  running = true
  const url = `postgres://testdb:${password}@127.0.0.1:${port}/postgres?sslmode=disable`
  execFileSync('cargo', ['test', '--locked', '--test', 'database', '--', '--ignored', '--nocapture'],
    { ...options, env: { ...process.env, TEST_DATABASE_URL: url, TEST_AUTH_SCHEMA: '1' } })
} finally {
  if (running) execFileSync('pg_ctl', ['-D', data, '-m', 'fast', '-w', 'stop'], options)
  if (dirname(realpathSync(dir)) === root && realpathSync(dir) === dir) rmSync(dir, { recursive: true })
}
