// The menu a harness shows in its terminal ("Do you want to proceed? ❯ 1. Yes 2. No"), read from the screen's lines so
// that the conversation can show it with buttons. Two kinds are known: numbered answers, whose digit answers, and a plain
// list, where the arrows move the cursor (❯) and Enter answers. Anything else gives null, and the user answers in the
// terminal.
(() => {
  const FRAME = /^[\s│┃|]+|[\s│┃|]+$/g;
  const RULE = /^[\s─━═╌┄▔▁╭╮╰╯┌┐└┘-]{6,}$/;
  const OPTION = /^([❯›▶>])?\s*(\d)[.)]\s+(\S.*)$/;
  // answers that open a field or a list to tick: their digit does not answer by itself
  const FIELD = /^(type something|other\b|\[.?\])/i;
  const MAX_GAP = 4;        // lines of explanation between two answers

  // what is asked: the lines above the first answer, up to the rule that opens the dialog
  function above(lines, first) {
    const asked = [];
    for (let i = first - 1; i >= 0 && asked.length < 40; i--) {
      if (/^[\s─━═▔▁╭╮┌┐]{6,}$/.test(lines[i])) break;
      if (/^[\s╌┄]{6,}$/.test(lines[i])) { asked.unshift(""); continue; }
      asked.unshift(lines[i].replace(/^\s*[│┃]|[│┃]\s*$/g, "").trimEnd());
    }
    const margin = Math.min(...asked.filter((l) => l.trim()).map((l) => l.search(/\S/)));
    return asked.map((l) => l.slice(margin)).join("\n").replace(/\n{3,}/g, "\n\n").replace(/^\n+|\n+$/g, "");
  }

  // a list without numbers: the answers start in the same column as the one the cursor is on
  function plain(lines) {
    const rows = lines.map((l) => l.replace(/[│┃]/g, " ").trimEnd());
    let at = rows.length - 1;
    while (at >= 0 && !/^\s*[❯›▶]\s+\S/.test(rows[at])) at--;
    if (at < 0) return null;
    const col = /^\s*[❯›▶]\s+/.exec(rows[at])[0].length;
    const start = (i) => (rows[i] ? rows[i].search(/\S/) : -1);
    let first = at, last = at;
    while (first > 0 && start(first - 1) >= col) first--;
    while (last < rows.length - 1 && start(last + 1) >= col) last++;
    const answers = [];
    let cursor = 0;
    for (let i = first; i <= last; i++) {
      if (i === at) cursor = answers.length;
      if (i === at || start(i) === col) answers.push({ key: "", label: rows[i].slice(col), about: "" });
      else if (!answers.length) return null;
      else { const a = answers[answers.length - 1]; a.about += (a.about ? " " : "") + rows[i].trim(); }
    }
    if (answers.length < 2 || answers.some((a) => /^(\d[.)]\s|\[.?\]|[◯◉☐☑☒])/.test(a.label))) return null;
    return { text: above(lines, first), answers, cursor };
  }

  // The field to write in (a cursor between two rules) is back at the bottom: no menu is open, and a list above it is
  // only what was said.
  function closed(lines) {
    let at = lines.length - 1;
    while (at >= 0 && !/^[\s│┃]*[❯›▶]/.test(lines[at])) at--;
    return at > 0 && RULE.test(lines[at - 1]) && lines.slice(at + 1).some((l) => RULE.test(l)) && !OPTION.test(lines[at].replace(FRAME, ""));
  }
  function read(lines) {
    if (closed(lines)) return null;
    return numbered(lines) || plain(lines);
  }
  function numbered(lines) {
    const rows = lines.map((l) => l.replace(FRAME, ""));
    const options = rows.map((r) => OPTION.exec(r));
    let at = rows.length - 1;
    while (at >= 0 && !(options[at] && options[at][1])) at--;   // the answer the cursor is on
    if (at < 0) return null;
    // up to "1.", then down to the last number that follows
    let first = at;
    for (let n = +options[at][2], i = at - 1, gap = 0; n > 1; i--) {
      if (i < 0 || gap > MAX_GAP) return null;
      if (options[i] && +options[i][2] === n - 1) { n--; first = i; gap = 0; } else gap++;
    }
    if (+options[first][2] !== 1) return null;
    const answers = [];
    let last = first;
    for (let i = first, n = 1, gap = 0; i < rows.length && gap <= MAX_GAP; i++) {
      const o = options[i];
      if (o && +o[2] === n) { answers.push({ key: o[2], label: o[3].trim(), about: "" }); n++; last = i; gap = 0; continue; }
      gap++;
    }
    if (answers.length < 2) return null;
    if (answers.some((a) => /^\[.?\]/.test(a.label))) return null;   // several answers to tick
    // the lines under an answer explain it, or are the end of its label
    for (let i = first, a = -1; i < last; i++) {
      if (options[i] && answers[a + 1] && options[i][2] === answers[a + 1].key) { a++; continue; }
      if (rows[i] && !RULE.test(rows[i])) answers[a].about += (answers[a].about ? " " : "") + rows[i];
    }
    return { text: above(lines, first), answers: answers.filter((a) => !FIELD.test(a.label)) };
  }

  window.CodeMenuScreen = { read, closed };
})();
