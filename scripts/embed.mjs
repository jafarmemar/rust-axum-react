// Consume this build's in-memory output. Never pick up old files from dist/.
import { build } from 'vite'
import { createHash } from 'node:crypto'
import { gzipSync } from 'node:zlib'
import { extname, join } from 'node:path'
import { readFileSync, writeFileSync } from 'node:fs'
import config from '../config.json' with { type: 'json' }

const directory = process.argv[2]
const mime = {
  '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png',
  '.webp': 'image/webp', '.avif': 'image/avif', '.jpg': 'image/jpeg',
}
const bundle = await build({ mode: 'production', build: { write: false } })
if (![config.port, config.vitePort].every(p => Number.isInteger(p) && p > 0 && p <= 65535)
    || config.port === config.vitePort) throw Error('Choose two distinct ports in config.json (1–65535)')
const manifest = [`pub const DEFAULT_PORT: u16 = ${config.port};`]
const assets = []
const notices = ['react', 'react-dom', 'scheduler', 'react-router', 'htmx.org', 'tailwindcss', '@fontsource-variable/manrope']
  .map(name => {
    const file = name === 'react-router' ? 'LICENSE.md' : 'LICENSE'
    return name + '\n' + readFileSync(join('node_modules', name, file), 'utf8')
  }).join('\n\n')
writeFileSync(join(directory, 'frontend-notices.txt'), notices)
function embed(name, bytes) {
  writeFileSync(join(directory, name), bytes)
  return `include_bytes!(concat!(env!("OUT_DIR"), "/${name}"))`
}
for (const item of bundle.output) {
  const path = item.fileName
  const type = mime[extname(path)]
  if (!type || !/^assets\/[\w.-]+$/.test(path)) throw Error(`Unexpected asset: ${path}`)
  const name = path.slice('assets/'.length)
  const bytes = Buffer.from(item.type === 'chunk' ? item.code : item.source)
  const tag = createHash('sha256').update(bytes).digest('hex').slice(0, 32)
  const compressed = gzipSync(bytes, { level: 9 })
  const gzip = compressed.length < bytes.length * 0.9 ? `Some(${embed(name+'.gz', compressed)})` : 'None'
  assets.push(`Asset { name: "${name}", mime: "${type}", etag: "W/\\"${tag}\\"", raw: ${embed(name, bytes)}, gzip: ${gzip} }`)
  if (item.type === 'chunk' && item.isEntry) {
    manifest.push(`const ${item.name.toUpperCase()}: &str = "/${path}";`)
  } else if (name.startsWith('style-') && name.endsWith('.css')) {
    manifest.push(`const STYLE: &str = "/${path}";`)
  }
}
manifest.push(`static ASSETS: &[Asset] = &[\n${assets.join(',\n')}\n];`)
writeFileSync(join(directory, 'assets.rs'), manifest.join('\n'))
