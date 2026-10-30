// session 链路闭环：日志 → 会话 → .sy → 会话，逐字段比对。
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const require = createRequire(import.meta.url);
const rebec = require('../rebec.node');

const home = process.env.USERPROFILE;
const log = join(home, '.dsh', 'sessions', '--D-dev--', '0043c6b8-784b-48e5-96ec-e3a785df8f11', 'session.jsonl.zstd');
const bytes = readFileSync(log);
console.log('日志字节 =', bytes.length);

const sessionJson = rebec.sessionFromLog(bytes);
const session = JSON.parse(sessionJson);
console.log('会话 id  =', session.header.id);
console.log('事件数   =', session.events.length);

const sy = rebec.sessionToSy(sessionJson, true, null);
console.log('.sy 字节 =', sy.length);

const backJson = rebec.syToSession(sy);
const back = JSON.parse(backJson);
console.log('还原 id  =', back.header.id);
console.log('还原事件 =', back.events.length);

const sameHeader = JSON.stringify(session.header) === JSON.stringify(back.header);
const sameEvents = JSON.stringify(session.events) === JSON.stringify(back.events);
console.log('header 深等 =', sameHeader);
console.log('events 深等 =', sameEvents);
if (!sameHeader || !sameEvents) {
  console.log('首条不一致：');
  for (let i = 0; i < Math.max(session.events.length, back.events.length); i++) {
    const a = JSON.stringify(session.events[i]);
    const b = JSON.stringify(back.events[i]);
    if (a !== b) {
      console.log('  #' + i + ' 原:', (a || '').slice(0, 120));
      console.log('  #' + i + ' 还:', (b || '').slice(0, 120));
      break;
    }
  }
}
