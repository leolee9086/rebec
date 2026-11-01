import { createRequire } from 'node:module'
import { statSync } from 'node:fs'
import { join } from 'node:path'
const require = createRequire(import.meta.url)
const rebec = require('../rebec.node')

const home = process.env.USERPROFILE
const big = join(home, '.dsh', 'sessions', '--D-dev--', 'session-926f8ec0-ba38-4d1b-aa0d-c2c34e2cf9d7', 'session.v4.jsonl.zstd')
const total = statSync(big).size
console.log('file size:', total)

let offset = 0
const rounds = []
for (let i = 0; i < 200; i += 1) {
  const win = JSON.parse(rebec.sessionScanLog(big, offset, 2000))
  rounds.push({ from: offset, to: win.nextOffset, events: win.events.length, done: win.done, torn: win.torn })
  offset = win.nextOffset
  if (win.done) break
}
console.log('rounds:', rounds.length, 'final:', offset)
for (const r of rounds.slice(-4)) console.log(r)
const bad = rounds.filter((r) => r.to > total || r.to <= r.from)
console.log('bad rounds:', bad.length)
for (const b of bad.slice(0, 5)) console.log('BAD', b)
