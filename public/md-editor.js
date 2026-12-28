// Markdown, both ways (mdToHtml, htmlToMd), and the live formatting of an editable box: "# ", "- ", **bold**, *italic*.
// Shared by the meeting notes (notes.js), the mail (mail-ui.js), the boxes written to an AI (rich-box.js) and the answers.

const escHtml = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

function mdInline(s) {
  const codes = [], kept = [];
  // a backslash keeps the next character as text (names and words escaped by NoteExport.mdText)
  s = s.replace(/\\([\\`*_[\]<>#])/g, (_, c) => { kept.push(c); return "\u0001" + (kept.length - 1) + "\u0001"; });
  let t = escHtml(s).replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return "\u0000" + (codes.length - 1) + "\u0000"; });
  t = t.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>');
  t = t.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  t = t.replace(/(^|[^*])\*([^*\s][^*]*?)\*(?!\*)/g, "$1<em>$2</em>");
  t = t.replace(/(^|[^\w])_([^_\s][^_]*?)_(?![\w])/g, "$1<em>$2</em>");
  t = t.replace(/\u0000(\d+)\u0000/g, (_, i) => "<code>" + codes[i] + "</code>");
  return t.replace(/\u0001(\d+)\u0001/g, (_, i) => escHtml(kept[i]));
}

// deep: headings down to ###### (exports nest the summary under a section); the editor keeps three levels.
function mdToHtml(md, deep) {
  const lines = String(md || "").replace(/\r/g, "").split("\n");
  let html = "";
  const stack = [];
  const closeAll = () => { while (stack.length) html += "</li></" + stack.pop().type + ">"; };
  for (const line of lines) {
    const m = line.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
    if (m) {
      const top0 = stack[stack.length - 1];
      const indent = Math.min(Math.floor(m[1].replace(/\t/g, "  ").length / 2), top0 ? top0.indent + 1 : 0);
      const type = /\d/.test(m[2]) ? "ol" : "ul";
      while (stack.length && stack[stack.length - 1].indent > indent) html += "</li></" + stack.pop().type + ">";
      let top = stack[stack.length - 1];
      if (top && top.indent === indent && top.type !== type) { html += "</li></" + stack.pop().type + ">"; top = stack[stack.length - 1]; }
      if (top && top.indent === indent) html += "</li><li>";
      else { html += "<" + type + "><li>"; stack.push({ type, indent }); }
      html += mdInline(m[3]) || "<br>";
      continue;
    }
    closeAll();
    let h;
    if ((h = line.match(deep ? /^(#{1,6})\s+(.*)$/ : /^(#{1,3})\s+(.*)$/))) html += `<h${h[1].length}>${mdInline(h[2]) || "<br>"}</h${h[1].length}>`;
    else if ((h = line.match(/^>\s?(.*)$/))) html += `<blockquote>${mdInline(h[1]) || "<br>"}</blockquote>`;
    else html += `<p>${mdInline(line) || "<br>"}</p>`;
  }
  closeAll();
  return html;
}

// An answer of the AI: mdToHtml plus what a model writes beyond the notes (code blocks, tables, rules), blank lines dropped.
function answerHtml(md) {
  const lines = String(md || "").replace(/\r/g, "").split("\n");
  const cells = (l) => l.trim().replace(/^\||\|$/g, "").split("|").map((c) => mdInline(c.trim()));
  const isRow = (l) => /^\s*\|.*\|\s*$/.test(l || "");
  let html = "", text = [];
  const flush = () => { if (text.length) html += mdToHtml(text.join("\n"), true); text = []; };
  for (let i = 0; i < lines.length; i++) {
    const fence = lines[i].match(/^\s*(```+|~~~+)/);
    if (fence) {
      flush();
      const code = [];
      while (++i < lines.length && !lines[i].trim().startsWith(fence[1])) code.push(lines[i]);
      html += "<pre><code>" + escHtml(code.join("\n")) + "</code></pre>";
    } else if (isRow(lines[i]) && /^\s*\|?[\s:|-]*-[\s:|-]*$/.test(lines[i + 1] || "")) {
      flush();
      html += '<div class="md-table"><table><thead><tr>' + cells(lines[i]).map((c) => `<th>${c}</th>`).join("") + "</tr></thead><tbody>";
      for (i += 2; i < lines.length && isRow(lines[i]); i++) html += "<tr>" + cells(lines[i]).map((c) => `<td>${c}</td>`).join("") + "</tr>";
      i--;
      html += "</tbody></table></div>";
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(lines[i])) { flush(); html += "<hr>"; }
    else if (lines[i].trim()) text.push(lines[i]);
    else if (!/^\s*([-*+]|\d+[.)])\s/.test(lines.slice(i + 1).find((l) => l.trim()) || "")) flush();   // a list goes on over a blank line
  }
  flush();
  return html;
}

// The same answer as it is said aloud: no marks, no code, no address.
function mdSpoken(md) {
  return String(md || "").replace(/\r/g, "")
    .replace(/^[ \t]*(```+|~~~+)[\s\S]*?(^[ \t]*\1\s*$|(?![\s\S]))/gm, "")
    .replace(/^[ \t]*\|?[ \t:|-]*-[ \t:|-]*\|[ \t:|-]*$/gm, "")
    .replace(/^[ \t]*\|(.*)\|[ \t]*$/gm, (_, r) => r.split("|").map((c) => c.trim()).filter(Boolean).join(", ") + ".")
    .replace(/^[ \t]*([-*_])([ \t]*\1){2,}[ \t]*$/gm, "")
    .replace(/^[ \t]*(#{1,6}|>|[-*+])[ \t]+/gm, "")
    .replace(/\[([^\]]+)\]\(https?:\/\/[^\s)]+\)/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/(^|[^*\w])\*([^*\s][^*\n]*?)\*(?!\*)/g, "$1$2")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\n{3,}/g, "\n\n").trim();
}

const BLOCK_TAGS = /^(P|DIV|H[1-6]|UL|OL|LI|BLOCKQUOTE)$/;

function htmlToMd(root) {
  const out = [];
  const wrap = (inner, mark) => {
    const m = inner.match(/^(\s*)([\s\S]*?)(\s*)$/);
    return m[2] ? m[1] + mark + m[2] + mark + m[3] : inner;
  };
  const inline = (node) => {
    let s = "";
    for (const n of node.childNodes) {
      if (n.nodeType === 3) { s += n.nodeValue; continue; }
      if (n.nodeType !== 1) continue;
      const tag = n.tagName;
      if (tag === "BR") s += "\n";
      else if (tag === "STRONG" || tag === "B") s += wrap(inline(n), "**");
      else if (tag === "EM" || tag === "I") s += wrap(inline(n), "*");
      else if (tag === "CODE") s += n.textContent.trim() ? "`" + n.textContent + "`" : "";
      else if (tag === "A") {
        const href = n.getAttribute("href") || "";
        s += /^https?:\/\//.test(href) ? `[${inline(n)}](${href})` : inline(n);
      } else if (tag === "UL" || tag === "OL") { }
      else s += inline(n);
    }
    return s;
  };
  const clean = (s) => s.replace(/[ ]/g, " ").replace(/​/g, "").replace(/\n+$/, "");
  const lines = (s) => clean(s).split("\n");
  const list = (el, depth) => {
    let i = 1;
    for (const c of el.children) {
      if (c.tagName === "LI") {
        const own = document.createElement("div");
        for (const n of c.childNodes) if (!(n.nodeType === 1 && /^(UL|OL)$/.test(n.tagName))) own.appendChild(n.cloneNode(true));
        const mark = el.tagName === "OL" ? i++ + ". " : "- ";
        out.push("  ".repeat(depth) + mark + clean(inline(own)).replace(/\n/g, " "));
        for (const sub of c.children) if (/^(UL|OL)$/.test(sub.tagName)) list(sub, depth + 1);
      } else if (/^(UL|OL)$/.test(c.tagName)) list(c, depth + 1);
    }
  };
  const block = (el) => {
    let run = null;
    const flush = () => { if (run) { const t = clean(inline(run)); if (t.trim()) out.push(...lines(t)); run = null; } };
    for (const n of el.childNodes) {
      if (n.nodeType === 3 || (n.nodeType === 1 && !BLOCK_TAGS.test(n.tagName) && n.tagName !== "BR")) {
        (run = run || document.createElement("div")).appendChild(n.cloneNode(true));
        continue;
      }
      if (n.nodeType !== 1) continue;
      flush();
      const tag = n.tagName;
      if (/^H[1-6]$/.test(tag)) out.push("#".repeat(Math.min(3, +tag[1])) + " " + clean(inline(n)).replace(/\n/g, " "));
      else if (tag === "UL" || tag === "OL") list(n, 0);
      else if (tag === "BLOCKQUOTE") {
        const start = out.length;
        if ([...n.children].some((c) => BLOCK_TAGS.test(c.tagName))) block(n); else out.push(...lines(inline(n)));
        for (let k = start; k < out.length; k++) out[k] = "> " + out[k];
      } else if (tag === "BR") out.push("");
      else if ([...n.children].some((c) => BLOCK_TAGS.test(c.tagName))) block(n);
      else out.push(...lines(inline(n)));
    }
    flush();
  };
  block(root);
  return out.join("\n").replace(/\s+$/, "");
}

// Live formatting of `editor` (contenteditable). onChange() after each input. -> { refreshPlaceholder, caretBlock, textBeforeCaret }
function wireMarkdown(editor, onChange) {
  document.execCommand("defaultParagraphSeparator", false, "p");
  function caretBlock() {
    const sel = getSelection();
    if (!sel.rangeCount || !editor.contains(sel.focusNode)) return null;
    let n = sel.focusNode;
    while (n && n !== editor) {
      if (n.nodeType === 1 && BLOCK_TAGS.test(n.tagName) && n.tagName !== "UL" && n.tagName !== "OL") return n;
      n = n.parentNode;
    }
    return null;
  }
  function textBeforeCaret(block) {
    const sel = getSelection();
    const r = document.createRange();
    r.setStart(block, 0);
    r.setEnd(sel.focusNode, sel.focusOffset);
    return { text: r.toString().replace(/ /g, " "), range: r };
  }

  function blockShortcut() {
    const b = caretBlock();
    if (!b || b.tagName === "LI" || /^H\d$/.test(b.tagName)) return;
    const { text, range } = textBeforeCaret(b);
    const cmds = { "# ": ["formatBlock", "h1"], "## ": ["formatBlock", "h2"], "### ": ["formatBlock", "h3"],
      "- ": ["insertUnorderedList"], "* ": ["insertUnorderedList"], "1. ": ["insertOrderedList"], "> ": ["formatBlock", "blockquote"] };
    const c = cmds[text];
    if (!c) return;
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    document.execCommand("delete");
    document.execCommand(c[0], false, c[1]);
  }

  function inlineShortcut() {
    const sel = getSelection();
    const tn = sel.focusNode;
    if (!tn || tn.nodeType !== 3 || !editor.contains(tn)) return;
    const before = tn.nodeValue.slice(0, sel.focusOffset);
    const rules = [
      [/\*\*([^*\n]+)\*\*$/, "strong", 0],
      [/(^|[^*])\*([^*\s][^*\n]*)\*$/, "em", 1],
      [/(^|[^\w])_([^_\s][^_\n]*)_$/, "em", 1],
      [/`([^`\n]+)`$/, "code", 0],
    ];
    for (const [re, tag, pre] of rules) {
      const m = before.match(re);
      if (!m) continue;
      const inner = pre ? m[2] : m[1];
      if (!inner.trim()) return;
      const start = m.index + (pre ? m[1].length : 0);
      const r = document.createRange();
      r.setStart(tn, start);
      r.setEnd(tn, sel.focusOffset);
      sel.removeAllRanges();
      sel.addRange(r);
      document.execCommand("insertHTML", false, `<${tag}>${escHtml(inner)}</${tag}>` + (tag === "code" ? "​" : ""));
      if (tag === "strong" && document.queryCommandState("bold")) document.execCommand("bold");
      if (tag === "em" && document.queryCommandState("italic")) document.execCommand("italic");
      return;
    }
  }

  function refreshPlaceholder() {
    editor.classList.toggle("is-empty", !editor.textContent.trim() && !editor.querySelector("li,h1,h2,h3,blockquote"));
  }

  editor.addEventListener("input", (e) => {
    if (e.inputType === "insertText" && e.data === " ") blockShortcut();
    else if (e.inputType === "insertText" && /[*_`]/.test(e.data || "")) inlineShortcut();
    if (!editor.firstElementChild) editor.innerHTML = "<p><br></p>";
    refreshPlaceholder();
    if (onChange) onChange();
  });

  editor.addEventListener("keydown", (e) => {
    const b = caretBlock();
    if (e.key === "Tab" && b && b.tagName === "LI") {
      e.preventDefault();
      document.execCommand(e.shiftKey ? "outdent" : "indent");
      return;
    }
    if (!b || !getSelection().isCollapsed) return;
    const special = /^H\d$/.test(b.tagName) || b.tagName === "BLOCKQUOTE";
    if (e.key === "Backspace" && special && textBeforeCaret(b).text === "") {
      e.preventDefault();
      document.execCommand("formatBlock", false, "p");
    }
    if (e.key === "Enter" && !e.shiftKey && b.tagName === "BLOCKQUOTE" && !b.textContent.trim()) {
      e.preventDefault();
      document.execCommand("formatBlock", false, "p");
    }
  });

  editor.addEventListener("paste", (e) => {
    e.preventDefault();
    const t = e.clipboardData.getData("text/plain");
    if (!t) return;
    if (/\n/.test(t) || /^(#{1,3} |[-*] |\d+\. |> )/.test(t)) document.execCommand("insertHTML", false, mdToHtml(t));
    else document.execCommand("insertText", false, t);
  });
  // caretBlock and textBeforeCaret: for who inserts a text at the caret from outside (a dictation into the note)
  return { refreshPlaceholder, caretBlock, textBeforeCaret };
}
