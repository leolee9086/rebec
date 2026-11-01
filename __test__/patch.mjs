import { readFileSync, writeFileSync } from 'node:fs'
const path = 'D:/dev/rebec/src/session.rs'
let text = readFileSync(path, 'utf8')
const before = `        let (frames, torn_at) = frame_ranges(&buffer[cursor..])?;
        for (start, end) in frames {
            let abs_start = cursor + start;
            let abs_end = cursor + end;`
const after = `        // frames 的偏移是相对 scan_base 的:循环内 cursor 会前进,不能拿它当基准。
        let scan_base = cursor;
        let (frames, torn_at) = frame_ranges(&buffer[scan_base..])?;
        for (start, end) in frames {
            let abs_start = scan_base + start;
            let abs_end = scan_base + end;`
if (!text.includes(before)) { console.error('pattern not found'); process.exit(1) }
text = text.replace(before, after)
writeFileSync(path, text)
console.log('patched')
