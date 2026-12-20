// Plain node check of #523: the sphere's mood tag is stripped from the answer, synonyms are accepted, anything
// else is ignored without error. Run: node test/mood.js
const assert = require("assert");
const mood = require("../mood");

const one = (raw) => mood.parse(raw);
assert.deepStrictEqual(one("Bonjour ! [[HUMEUR: content]]"), { text: "Bonjour !", mood: "happy" });
assert.deepStrictEqual(one("Je regarde.\n[[MOOD: curious]]\n"), { text: "Je regarde.", mood: "curious" });
assert.deepStrictEqual(one("Désolé, je ne peux pas.[[ HUMEUR = désolé ]]"), { text: "Désolé, je ne peux pas.", mood: "sorry" });
assert.deepStrictEqual(one("Attention, fichier risque.[[HUMEUR: vigilant]]"), { text: "Attention, fichier risque.", mood: "alert" });
assert.deepStrictEqual(one("[[humeur: sereine]] Tout va bien."), { text: "Tout va bien.", mood: "calm" });
assert.deepStrictEqual(one("[[HUMEUR: calm]] ok"), { text: "ok", mood: "calm" });
assert.deepStrictEqual(one("Un mot joyeux [[HUMEUR: joy]]"), { text: "Un mot joyeux", mood: "happy" });
assert.deepStrictEqual(one("Vamos [[HUMEUR: feliz]]"), { text: "Vamos", mood: "happy" });
assert.deepStrictEqual(one("Спасибо [[HUMEUR: спокойно]]"), { text: "Спасибо", mood: "calm" });

// unknown mood: the tag is removed anyway, no error, no mood
assert.deepStrictEqual(one("Texte [[HUMEUR: inconnu]]"), { text: "Texte", mood: "" });
assert.deepStrictEqual(one("Texte [[HUMEUR: ]]"), { text: "Texte", mood: "" });
// no tag: text untouched
assert.deepStrictEqual(one("Rien du tout"), { text: "Rien du tout", mood: "" });
// several tags: the last known one wins, none left in the text
const multi = one("A [[HUMEUR: calme]] B [[MOOD: happy]]");
assert.deepStrictEqual([multi.text, multi.mood], ["A  B", "happy"]);
assert.ok(!/HUMEUR|MOOD/i.test(multi.text), "the tag never stays in the text");
// the tag inside a sentence is removed, the sentence stays
assert.strictEqual(one("Coucou [[HUMEUR: curieux]] !").text, "Coucou  !");

// prompt only mentions the five moods and an example
const p = mood.promptSection();
for (const w of ["calme", "content", "curieux", "désolé", "alerte", "[[HUMEUR"]) assert.ok(p.includes(w), w);
assert.deepStrictEqual(mood.MOODS, ["calm", "happy", "curious", "sorry", "alert"]);
console.log("mood: ok");
