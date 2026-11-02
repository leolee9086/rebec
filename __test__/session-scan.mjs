// session 扫描窗口的正确性验证：分批读出来的东西必须和全量解析逐条一致。
import { createRequire } from 'node:module'
import { readFileSync, copyFileSync, truncateSync, statSync, mkdtempSync, rmSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { tmpdir } from 'node:os'

const require = createRequire(import.meta.url)
const rebec = require('../rebec.node')

let failures = 0
function check(ok, label, detail) {
  if (ok) { console.log('  PASS', label) }
  else { failures += 1; console.log('  FAIL', label, detail === undefined ? '' : detail) }
}

/** 忽略键顺序的深比较（serde_json 不保证键序，JSON.stringify 会假失败）。 */
function deepEqual(a, b) {
  if (a === b) return true
  if (typeof a !== typeof b) return false
  if (a === null || b === null) return false
  if (Array.isArray(a) !== Array.isArray(b)) return false
  if (Array.isArray(a)) return a.length === b.length && a.every((item, i) => deepEqual(item, b[i]))
  if (typeof a === 'object') {
    const ka = Object.keys(a)
    const kb = Object.keys(b)
    if (ka.length !== kb.length) return false
    return ka.every((key) => Object.hasOwn(b, key) && deepEqual(a[key], b[key]))
  }
  return false
}

function scanAll(path, limit) {
  let offset = 0
  let header = null
  const events = []
  let rounds = 0
  let bytesRead = 0
  for (;;) {
    const win = JSON.parse(rebec.sessionScanLog(path, offset, limit))
    if (rounds === 0) header = win.header
    events.push(...win.events)
    bytesRead += win.nextOffset - offset
    offset = win.nextOffset
    rounds += 1
    if (win.done) break
    if (rounds > 100000) throw new Error('扫描不收敛')
  }
  return { header, events, rounds, bytesRead, finalOffset: offset }
}

const home = process.env.USERPROFILE
const work = mkdtempSync(join(tmpdir(), 'rebec-scan-'))
// 不钉死具体会话:从本机 logs 里挑两份真实日志(小的一份做逐条比对,大的一份做大文件读)。
const sessionsRoot = join(home, '.dsh', 'sessions')
const candidates = []
for (const project of readdirSync(sessionsRoot)) {
  const projectDir = join(sessionsRoot, project)
  let entries
  try { entries = readdirSync(projectDir) } catch { continue }
  for (const session of entries) {
    const file = join(projectDir, session, 'session.v4.jsonl.zstd')
    try { candidates.push({ file, size: statSync(file).size }) } catch { continue }
  }
}
if (candidates.length === 0) {
  console.log('SKIP: 本机没有 session.v4.jsonl.zstd 可供验证')
  process.exit(0)
}
candidates.sort((left, right) => left.size - right.size)
const smallSource = candidates[Math.min(candidates.length - 1, Math.floor(candidates.length * 0.3))].file
const bigSource = candidates[candidates.length - 1].file

// 静态副本：原文件可能正被写入，快照才能给出确定的期望值。
const small = join(work, 'small.v4.jsonl.zstd')
copyFileSync(smallSource, small)
const smallBytes = readFileSync(small)

console.log('== 1. 小会话：全量 vs 分批 ==')
const full = JSON.parse(rebec.sessionFromLog(smallBytes))
console.log('  文件', smallBytes.length, '字节，全量', full.events.length, '事件')
for (const limit of [1, 7, 50, 500, 5000]) {
  const got = scanAll(small, limit)
  check(deepEqual(got.header, full.header), 'limit=' + limit + ' header 一致')
  check(got.events.length === full.events.length, 'limit=' + limit + ' 事件数 ' + got.events.length + ' = ' + full.events.length)
  let firstDiff = -1
  for (let i = 0; i < full.events.length; i += 1) {
    if (!deepEqual(got.events[i], full.events[i])) { firstDiff = i; break }
  }
  check(firstDiff === -1, 'limit=' + limit + ' 逐条一致', firstDiff === -1 ? '' : '首个差异 #' + firstDiff)
  check(got.bytesRead === smallBytes.length, 'limit=' + limit + ' 读取字节数 = 文件长度', got.bytesRead + ' vs ' + smallBytes.length)
}

console.log('== 2. 大会话（静态副本）：分批读完，只计数不攒事件 ==')
const big = join(work, 'big.v4.jsonl.zstd')
copyFileSync(bigSource, big)
const bigSize = statSync(big).size
const started = Date.now()
let offset = 0
let count = 0
let rounds = 0
let peakRss = 0
let headerId = null
let firstEvent = null
let lastEvent = null
for (;;) {
  const win = JSON.parse(rebec.sessionScanLog(big, offset, 2000))
  if (rounds === 0) headerId = win.header?.id
  if (win.events.length > 0) {
    if (firstEvent === null) firstEvent = win.events[0]
    lastEvent = win.events[win.events.length - 1]
  }
  count += win.events.length
  offset = win.nextOffset
  rounds += 1
  peakRss = Math.max(peakRss, process.memoryUsage().rss)
  if (win.done) break
  if (rounds > 100000) throw new Error('扫描不收敛')
}
console.log('  大小', bigSize, '字节；轮数', rounds, '；耗时', Date.now() - started, 'ms；事件', count, '；峰值 RSS', Math.round(peakRss / 1048576), 'MB')
check(headerId === 'session-926f8ec0-ba38-4d1b-aa0d-c2c34e2cf9d7', '大会话 header.id')
check(count > 240000, '大会话事件数 > 240000', String(count))
check(offset === bigSize, '大会话读到文件末尾', offset + ' vs ' + bigSize)
check(Number.isSafeInteger(firstEvent?.seq), '第一条事件有 seq')
check(lastEvent?.seq === count - 1, '最后一条事件的 seq = 事件数 - 1', String(lastEvent?.seq) + ' vs ' + (count - 1))

console.log('== 3. 截断尾部：不完整 append 不能被当成事件 ==')
const truncated = join(work, 'truncated.v4.jsonl.zstd')
copyFileSync(small, truncated)
const cut = statSync(truncated).size - 100
truncateSync(truncated, cut)
const cutResult = scanAll(truncated, 500)
console.log('  截断到', cut, '字节，读到', cutResult.events.length, '事件')
check(cutResult.events.length < full.events.length, '截断后事件数变少')
let prefixOk = true
for (let i = 0; i < cutResult.events.length; i += 1) {
  if (!deepEqual(cutResult.events[i], full.events[i])) { prefixOk = false; break }
}
check(prefixOk, '截断后的事件是全量结果的前缀')

console.log('== 4. 续读：两批拼起来等于全量前缀，且不重不漏 ==')
const winA = JSON.parse(rebec.sessionScanLog(small, 0, 3))
const winB = JSON.parse(rebec.sessionScanLog(small, winA.nextOffset, 3))
check(winA.events.length >= 3, '第一批至少 3 条（帧边界收口，可能略多）', String(winA.events.length))
const joined = [...winA.events, ...winB.events]
let joinOk = true
for (let i = 0; i < joined.length; i += 1) {
  if (!deepEqual(joined[i], full.events[i])) { joinOk = false; break }
}
check(joinOk, '两批拼接与全量前缀逐条一致')

rmSync(work, { recursive: true, force: true })
console.log(failures === 0 ? '\nALL PASS' : '\n' + failures + ' FAILURES')
process.exitCode = failures === 0 ? 0 : 1
