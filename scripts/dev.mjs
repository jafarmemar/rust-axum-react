import { spawn } from 'node:child_process'
import { createServer } from 'vite'
import config from '../config.json' with { type: 'json' }

const vite = await createServer()
await vite.listen()
console.log(`Starting Axum at http://127.0.0.1:${config.port}`)
const child = spawn('cargo', ['run', '--locked'], {
  stdio: 'inherit',
  env: { ...process.env, VITE_DEV: String(config.vitePort) },
})
child.on('error', error => { throw error })
child.on('exit', async code => {
  await vite.close()
  process.exitCode = code ?? 1
})
