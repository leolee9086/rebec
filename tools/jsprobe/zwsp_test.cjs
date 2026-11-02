// 造一段带零宽空格的 fenced code block，喂给 zwsp_dbg.exe md2dom。
const b = String.fromCharCode(96);
process.stdout.write(b + b + b + "\na\u200bb\n" + b + b + b + "\n");
