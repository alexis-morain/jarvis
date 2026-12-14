// Plain node check (#225): hands-free stop phrases (exact match only) and Whisper noise filtering.
// The page code lives in public/app.js (not loadable in node): its stop-phrase table and helpers are evaluated from the source.
// Run: node test/voice-stop.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "..", "public", "app.js"), "utf8");
const a = src.indexOf("const STOP_PHRASES");
const b = src.indexOf("\nfunction isStopPhrase");
const end = src.indexOf("\n}", b) + 2;
assert.ok(a > 0 && b > a && end > b, "stop phrase code found in app.js");
const make = (LANG) => new Function("LANG", src.slice(a, end) + "; return { isStopPhrase, STOP_PHRASES };")(LANG);

let v = make("fr");
for (const t of ["stop", "Stop.", "STOP !", "Arrête", "arrête-toi", "C'est tout.", "ça suffit"]) assert.ok(v.isStopPhrase(t), t);
for (const t of ["stop le conteneur", "arrête la musique", "c'est tout à fait ça", "", "oui", "c'est bon"]) assert.ok(!v.isStopPhrase(t), t);
assert.ok(make("en").isStopPhrase("That's all."));
assert.ok(!make("en").isStopPhrase("stop the container"));
assert.ok(make("ru").isStopPhrase("Стоп!"));
assert.ok(make("ja").isStopPhrase("もういい"));
assert.ok(make("de").isStopPhrase("Das war's!"));
assert.ok(make("it").isStopPhrase("È tutto."));
assert.ok(make("ar").isStopPhrase("توقف"));
assert.ok(make("hi").isStopPhrase("रुको"));
assert.ok(make("zh").isStopPhrase("停止。"));
assert.ok(make("es").isStopPhrase("Basta"));
assert.ok(make("pt").isStopPhrase("É tudo"));
assert.ok(make("bn").isStopPhrase("থামো"));
assert.ok(make("de").isStopPhrase("stop"), "unknown language still knows stop");
assert.deepStrictEqual(Object.keys(v.STOP_PHRASES).sort(), ["ar", "bn", "de", "en", "es", "fr", "hi", "it", "ja", "pt", "ru", "zh"]);

const { isHallucination } = require("../stt")._test;
for (const t of ["Merci d'avoir regardé cette vidéo !", "Thank you for watching", "[Musique]", "*bruit*", "merci. merci. merci.", "Merci. Merci. Merci. Merci.", "Thank you. Thank you. Thank you.", "...", "- -", "♪"]) assert.ok(isHallucination(t), t);
for (const t of ["Merci beaucoup pour ton aide", "Merci. À demain.", "Oui oui, je vois", "Bonjour tout le monde", "Il y a 3 points"]) assert.ok(!isHallucination(t), t);

console.log("ok");
