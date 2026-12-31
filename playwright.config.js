import { defineConfig } from '@playwright/test'
import { readFileSync, mkdtempSync, mkdirSync, rmdirSync } from 'node:fs'
import { randomBytes } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'

const { port } = JSON.parse(readFileSync('config.json', 'utf8'))
const url = `http://127.0.0.1:${port}`
// All credentials are temporary. Tests never select an existing database or store.
const server = process.env.TEST_SERVER || 'cargo run --locked'
const proxy = process.env.TEST_PROXY_PORT
delete process.env.DATABASE_URL
delete process.env.AUTH_SESSION_SECONDS
if (!process.env.PLAYWRIGHT_SAMPLE_PASSWORD) {
  process.env.PLAYWRIGHT_SAMPLE_PASSWORD = randomBytes(24).toString('hex')
  const [bin, ...args] = server.endsWith('.exe') || server.endsWith('x86_64')
    ? [server] : ['cargo', 'run', '--quiet', '--locked', '--']
  process.env.PLAYWRIGHT_SAMPLE_HASH = execFileSync(bin, [...args, '--hash-password'], {
    input: process.env.PLAYWRIGHT_SAMPLE_PASSWORD, windowsHide: true,
  }).toString().trim()
  process.env.PLAYWRIGHT_FILE_TOKEN = randomBytes(32).toString('hex')
  mkdirSync('target', { recursive: true })
  const root = mkdtempSync(resolve('target/browser-files-'))
  process.env.PLAYWRIGHT_FILE_ROOT = root
  process.once('exit', () => {
    // Keep an incomplete transfer for diagnosis if a test failed.
    try { rmdirSync(root) } catch (error) {
      if (error.code !== 'ENOTEMPTY') throw error
    }
  })
}
const sample = (username, roles) => ({ username, roles, passwordHash: process.env.PLAYWRIGHT_SAMPLE_HASH })
export default defineConfig({
  testDir: './tests/browser',
  workers: 1,
  timeout: 20_000,
  use: {
    baseURL: proxy ? `https://localhost:${Number(proxy)}` : url,
    ignoreHTTPSErrors: Boolean(proxy),
    channel: process.env.BROWSER_CHANNEL,
    trace: 'off',
  },
  webServer: {
    command: server,
    env: {
      AUTH_USERS: JSON.stringify([sample('operator', ['Admin']), sample('reader', ['Customer']), sample('staff', ['Manager']), sample('visitor', [])]),
      FILE_TOKEN: process.env.PLAYWRIGHT_FILE_TOKEN, FILE_ROOT: process.env.PLAYWRIGHT_FILE_ROOT,
    },
    url,
    timeout: 180_000,
    reuseExistingServer: false,
  },
})
