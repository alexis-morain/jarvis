// What a spoken sentence alone does: "stop" ends the listening, "oui" confirms a card. Neither must be read into a
// longer request. Run: node test/voice-words.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ctx = { LANG: "fr", window: {} };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "public", "voice-words.js"), "utf8"), ctx);
const { isStop, isYes } = ctx.window.VoiceWords;

for (const t of ["Stop.", "Arrête !", "C'est tout"]) assert.ok(isStop(t), t);
assert.ok(!isStop("stop le conteneur"));
for (const t of ["Oui", "oui vas-y", "Je confirme.", "D'accord, merci"]) assert.ok(isYes(t), t);
for (const t of ["oui mais change l'objet", "non", "envoie un mail à Camille", ""]) assert.ok(!isYes(t), t);

console.log("voice-words: ok");
