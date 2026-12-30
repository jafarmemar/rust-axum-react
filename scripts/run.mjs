import { spawnSync } from 'node:child_process'
import config from '../config.json' with { type: 'json' }

// Only commands defined in the trusted checkout run here. Never read shell text from requests.
const key = process.argv[2]
if (!Object.hasOwn(config.scripts, key)) throw Error(`Unknown script: ${key}`)
const result = spawnSync(config.scripts[key], { stdio: 'inherit', shell: true })
if (result.error) throw result.error
process.exitCode = result.status ?? 1
