// A dictation into the open meeting note (window.insertDictation → insertIntoMeetingNote, public/notes.js).
// It reads the text before the caret with two helpers of the editor. They were moved into wireMarkdown()
// (public/md-editor.js) and the call stayed behind: "Can't find variable: caretBlock", the dictated text was lost.
// Run: node test/note-dictation.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (f) => fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8");
const notes = read("notes.js"), md = read("md-editor.js");

// what wireMarkdown() hands back, by name
const wire = md.slice(md.indexOf("function wireMarkdown("));
const handed = wire.slice(wire.lastIndexOf("\n  return {")).match(/\{([^}]*)\}/)[1].split(",").map((n) => n.trim()).filter(Boolean);
// what notes.js takes from it
const taken = notes.match(/\n?const (\{[^}]*\}) = wireMarkdown\(/);
assert.ok(taken, "notes.js wires its editor with wireMarkdown()");

const start = notes.indexOf("function insertIntoMeetingNote(");
assert.ok(start >= 0, "insertIntoMeetingNote not found in notes.js");
const insert = notes.slice(start, notes.indexOf("\n}\n", start)) + "\n}";

// The function runs with what notes.js really has in hand: the page's own objects, and what it took from the editor.
const run = (before, said) => {
  const typed = [];
  const range = { selectNodeContents() {}, collapse() {}, cloneRange() { return range; }, commonAncestorContainer: {} };
  const tools = { refreshPlaceholder() {}, caretBlock: () => ({}), textBeforeCaret: () => ({ text: before, range }) };
  const ctx = {
    editor: { contains: () => true, focus() {}, lastElementChild: null },
    getSelection: () => ({ rangeCount: 1, getRangeAt: () => range, removeAllRanges() {}, addRange() {} }),
    document: { createRange: () => range, execCommand: (cmd, ui, text) => typed.push(text) },
    scheduleSave() {},
    wireMarkdown: () => Object.fromEntries(handed.map((n) => [n, tools[n] || (() => {})])),
  };
  vm.runInNewContext("const " + taken[1] + " = wireMarkdown();\n" + insert + "\ninsertIntoMeetingNote(" + JSON.stringify(said) + ");", ctx);
  return typed;
};

// after a sentence: a space, then a capital
assert.deepStrictEqual(run("Première phrase.", "deuxième phrase "), [" Deuxième phrase "]);
// in the middle of one: a space, no capital
assert.deepStrictEqual(run("Première phrase et", "la suite "), [" la suite "]);
// in an empty note: a capital, no space
assert.deepStrictEqual(run("", "bonjour "), ["Bonjour "]);
// after a space: nothing added
assert.deepStrictEqual(run("Il a dit ", "oui "), ["oui "]);

console.log("note-dictation: ok");
