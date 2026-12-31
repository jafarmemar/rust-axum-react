import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'
import config from '../config.json' with { type: 'json' }

const linux = 'x86_64-unknown-linux-musl'
const windows = process.platform === 'win32' && process.arch === 'x64'
const target = process.env.CARGO_TARGET_DIR ?? 'target'
// Keep absolute Cargo registry and checkout paths out of public release binaries.
const paths = {
  cargo: process.env.CARGO_HOME ?? join(homedir(), '.cargo'),
  rustup: process.env.RUSTUP_HOME ?? join(homedir(), '.rustup'),
  app: process.cwd(),
}
const remap = Object.entries(paths).map(([name, path]) => `--remap-path-prefix=${path}=${name}`)
const release = ['build', '--locked', '--release', '--config', `target.'cfg(all())'.rustflags=${JSON.stringify(remap)}`]
if (config.html === false) release.push('--no-default-features')
const cargo = args => execFileSync('cargo', args, { stdio: 'inherit' })

if (windows) cargo(release)
cargo([...release, '--target', linux])
mkdirSync('build', { recursive: true })
if (windows) copyFileSync(join(target, 'release/rust-axum-react.exe'), 'build/rust-axum-react-x64.exe')
copyFileSync(join(target, linux, 'release/rust-axum-react'), 'build/rust-axum-react-x86_64')
console.log('Production binaries copied to build/')
