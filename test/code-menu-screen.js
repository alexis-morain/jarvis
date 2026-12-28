// Plain node check of public/code-menu-screen.js: the menus of a harness, read from its terminal's screen.
// The screens are those of Claude Code 2.1.358, shortened.
// Run: node test/code-menu-screen.js
const assert = require("assert");
global.window = {};
require("../public/code-menu-screen.js");
const { read, closed } = window.CodeMenuScreen;
const rule = "─".repeat(60), dots = "╌".repeat(60);

const permission = read([
  "❯ Corrige calc.py", "⏺ Update(calc.py)", rule, " Edit file", " calc.py", dots, " 2 -    return a - b", " 2 +    return a + b", dots,
  " Do you want to make this edit to calc.py?", " ❯ 1. Yes", "   2. Yes, and switch to accept edits", "   3. No", "", " esc to cancel",
]);
assert.deepStrictEqual(permission.answers.map((a) => a.key + a.label), ["1Yes", "2Yes, and switch to accept edits", "3No"]);
assert.ok(permission.text.startsWith("Edit file") && permission.text.endsWith("calc.py?"));
assert.ok(!permission.text.includes("╌") && !permission.text.includes("Corrige"));

// a list without numbers: where the cursor is counts
const trust = read([rule, " Trust this folder?", "", " /x/projet", "", " ❯ No, exit", "   Yes, I trust this folder", "", " enter to confirm · esc to cancel"]);
assert.deepStrictEqual(trust.answers.map((a) => a.label), ["No, exit", "Yes, I trust this folder"]);
assert.strictEqual(trust.cursor, 0);

// a question: each answer has its explanation, the field to type in is not a button
const question = read([rule, "Quelle base ?", "", "  1. SQLite", "     Un fichier.", "❯ 2. Postgres", "     Un serveur.", "  3. Type something.", rule, "  4. Chat about this", "", "Enter to select"]);
assert.deepStrictEqual(question.answers.map((a) => [a.key, a.about]), [["1", "Un fichier."], ["2", "Un serveur."], ["4", ""]]);

// no menu: the message sent is shown with the same cursor, above the field
const field = [rule, "❯ ", rule, "  ? for shortcuts"];
assert.strictEqual(read(["❯ 1. Lis calc.py", "  2. Corrige-le", "✳ Vibing…", ...field]), null);
assert.strictEqual(closed(["❯ Bonjour", ...field]), true);
assert.strictEqual(closed([rule, " Trust this folder?", " ❯ No, exit", "   Yes"]), false);
// several answers to tick, or nothing on screen: answered in the terminal
assert.strictEqual(read(["❯ 1. [ ] Un", "  2. [x] Deux", "  3. Submit"]), null);
assert.strictEqual(read([]), null);
assert.strictEqual(closed([]), false);
console.log("code-menu-screen: ok");
