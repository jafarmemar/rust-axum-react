import { spawn } from 'node:child_process'
import config from '../config.json' with { type: 'json' }

const vite = config.html === false ? null : await (await import('vite')).createServer()
await vite?.listen()
console.log(`Starting Axum at http://${config.host ?? '127.0.0.1'}:${config.port}`)
const child = spawn('cargo', ['run', '--locked', ...(vite ? [] : ['--no-default-features'])], {
  stdio: 'inherit',
  env: vite ? { ...process.env, VITE_DEV: String(config.vitePort) } : process.env,
})
child.on('error', error => { throw error })
child.on('exit', async code => {
  await vite?.close()
  process.exitCode = code ?? 1
})
