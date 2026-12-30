import { defineConfig } from '@playwright/test'
import { readFileSync } from 'node:fs'

const { port } = JSON.parse(readFileSync('config.json', 'utf8'))
const url = `http://127.0.0.1:${port}`
export default defineConfig({
  testDir: './tests/browser',
  workers: 1,
  timeout: 20_000,
  use: {
    baseURL: url,
    channel: process.env.BROWSER_CHANNEL,
    trace: 'retain-on-failure',
  },
  webServer: {
    command: process.env.TEST_SERVER || 'cargo run --locked',
    url,
    timeout: 180_000,
    reuseExistingServer: false,
  },
})
