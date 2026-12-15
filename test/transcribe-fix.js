// Plain node check of #363: at the end of a meeting, the AI clean-up pass corrects the text of the
// segments (misheard words, cut sentences, echo duplicates) while keeping their id, speaker and times,
// saves the raw transcript for going back, and on any failure keeps the raw version and logs it.
// Run: node test/transcribe-fix.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const transcribe = require("../transcribe");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-fix-"));
const onDisk = {};
const meetings = {
  read: (id) => (onDisk[id] ? JSON.parse(JSON.stringify(onDisk[id])) : null),
  write: (m) => { onDisk[m.id] = JSON.parse(JSON.stringify(m)); },
  list: () => Object.keys(onDisk).map((id) => ({ id })),
  dirOf: (id) => tmp,
  missingChunks: () => [],
};
const finals = [], sent = [];
let answers = [];

const seg = (id, speaker, start, end, text) => ({ id, rec: 1, chunk: 1, source: speaker === "Moi" ? "microphone" : "speaker", attribution: speaker === "Moi" ? "me" : "them", speaker, start_time: start, end_time: end, at: new Date(Date.parse("2026-12-14T10:00:00Z") + start * 1000).toISOString(), text });
const mkMeeting = (id, segments) => {
  onDisk[id] = {
    id, title: "Premier appel avec Dupont", status: "enregistrée", recordings: [{ rec: 1, startedAt: "2026-12-14T10:00:00Z", endedAt: "2026-12-14T10:20:00Z" }],
    attendees: [{ name: "Jean Dupont" }], chunks: [{ rec: 1, index: 1, offset: 0, duration: 30, audio: false, transcribed: true }],
    transcript: segments, transcriptFinal: true, notes: "",
  };
};

async function main() {
transcribe.init({
  meetings, dataDir: tmp,
  onFinal: (id) => finals.push(id),
  notify: (id, payload) => sent.push({ id, ...payload }),
  fixMeeting: {
    enabled: () => true,
    system: () => "CONSIGNE DE TEST",
    complete: async () => answers.shift() || null,
  },
});

// ---- pure helpers ----
transcribe._test.setFixBatchChars(30);
const long = seg("1-1-9", "Moi", 0, 5, "x".repeat(35));
assert.deepStrictEqual(transcribe._test.fixBatches([long, seg("1-1-8", "Moi", 6, 8, "court")]).length, 2, "a batch is closed past the char budget");
transcribe._test.setFixBatchChars(6000);
assert.deepStrictEqual(transcribe._test.fixBatches([]), []);
assert.strictEqual(transcribe._test.parseFixes('```json\n[{"i":"a","text":"ok"}]\n```').get("a"), "ok", "code fences tolerated");
assert.strictEqual(transcribe._test.parseFixes("je ne peux pas"), null);
assert.strictEqual(transcribe._test.parseFixes('{"corrections": []}'), null);
const list = [seg("a", "Moi", 0, 2, "un deux trois"), seg("b", "Moi", 3, 5, "quatre")];
assert.strictEqual(transcribe._test.applyFixes(list, new Map([["a", "un, deux, trois"], ["b", ""]], )), 1, "count of changed segments");
assert.strictEqual(list[0].text, "un, deux, trois");
assert.strictEqual(list[1].text, "quatre", "an empty answer is not a correction");
assert.strictEqual(transcribe._test.applyFixes(list, new Map([["b", "x".repeat(5000)]])), 0, "a runaway answer is not a correction");
assert.strictEqual(list[1].text, "quatre");
// #407: a segment of hesitations only may come back empty, and is then dropped; ids, speakers and the
// number of the other segments are untouched
const f = transcribe._test.fillerOnly;
assert.ok(f("Euh…") && f("hum, ben, euh") && f("Heuu. Mmh.") && !f("euh oui") && !f("bon") && !f("OK"));
const withFiller = [seg("p", "Moi", 0, 2, "euh bonjour à tous"), seg("q", "Jean Dupont", 3, 4, "Euh… hum."), seg("r", "Jean Dupont", 5, 7, "ben on commence")];
assert.strictEqual(transcribe._test.applyFixes(withFiller, new Map([["p", "Bonjour à tous"], ["q", ""], ["r", "On commence."]])), 3);
assert.deepStrictEqual(withFiller.map((s) => [s.id, s.speaker, s.text]), [["p", "Moi", "Bonjour à tous"], ["r", "Jean Dupont", "On commence."]]);
const kept = [seg("s", "Moi", 0, 2, "euh d'accord"), seg("t", "Moi", 3, 4, "oui")];
transcribe._test.applyFixes(kept, new Map([["s", ""], ["t", "Oui."]]));
assert.deepStrictEqual(kept.map((s) => [s.id, s.speaker, s.text]), [["s", "Moi", "euh d'accord"], ["t", "Moi", "Oui."]], "an empty answer for a real sentence is ignored: same ids, speakers and count");

// ---- the pass itself: success ----
mkMeeting("fix-ok-0001", [
  seg("1-1-0", "Moi", 0, 5, "bonjour monsieur Dupon"),
  seg("1-1-1", "Les autres", 6, 10, "bonjour, merci pour votre venu"),
]);
answers = ['Voici les corrections.\n[{"i":"1-1-0","text":"bonjour monsieur Dupont"},{"i":"1-1-1","text":"bonjour, merci pour votre venue"}]'];
await transcribe._test.fixMeetingPass("fix-ok-0001");
const ok = onDisk["fix-ok-0001"];
assert.deepStrictEqual(finals, ["fix-ok-0001"], "the summary starts once the pass is done");
assert.strictEqual(ok.transcriptFixed, true);
assert.ok(ok.transcriptFixedAt);
assert.strictEqual(ok.transcript[0].text, "bonjour monsieur Dupont");
assert.strictEqual(ok.transcript[1].text, "bonjour, merci pour votre venue");
assert.deepStrictEqual(ok.transcript.map((s) => [s.id, s.speaker, s.start_time, s.end_time]),
  [["1-1-0", "Moi", 0, 5], ["1-1-1", "Les autres", 6, 10]], "ids, speakers and times untouched");
assert.deepStrictEqual(ok.transcriptRaw.map((s) => s.text), ["bonjour monsieur Dupon", "bonjour, merci pour votre venu"], "the raw transcript is kept");
assert.deepStrictEqual(sent.find((s) => s.id === "fix-ok-0001" && s.segments).segments.map((s) => s.text), ok.transcript.map((s) => s.text), "the page sees the corrected segments");

// ---- the pass itself: failure keeps the raw version ----
mkMeeting("fix-ko-0001", [seg("1-1-0", "Moi", 0, 5, "texte brut")]);
answers = ["Je ne peux pas corriger cela."];
await transcribe._test.fixMeetingPass("fix-ko-0001");
const ko = onDisk["fix-ko-0001"];
assert.deepStrictEqual(finals, ["fix-ok-0001", "fix-ko-0001"], "the summary runs anyway");
assert.strictEqual(ko.transcript[0].text, "texte brut");
assert.strictEqual(ko.transcriptFixed, undefined);
assert.strictEqual(ko.transcriptRaw, undefined, "no raw copy saved when nothing changed");
assert.ok(!ko.transcriptFixedAt);

// ---- the pass refused (switch off, already fixed, no hook): the summary starts, nothing else changes ----
mkMeeting("fix-off-0001", [seg("1-1-0", "Moi", 0, 5, "texte brut")]);
const meetings2 = meetings;
transcribe.init({ meetings: meetings2, dataDir: tmp, onFinal: (id) => finals.push("off:" + id), fixMeeting: { enabled: () => false, system: () => "x", complete: async () => { throw new Error("must not be called"); } } });
await transcribe._test.fixMeetingPass("fix-off-0001");
assert.deepStrictEqual(finals[finals.length - 1], "off:fix-off-0001");
assert.strictEqual(onDisk["fix-off-0001"].transcript[0].text, "texte brut");

// ---- the log: what happened, never the transcribed text ----
const log = fs.readFileSync(path.join(tmp, "transcription.log"), "utf8").trim().split("\n");
assert.deepStrictEqual(log.map((l) => l.split(" ")[1]), ["fix-done", "fix-failed"], "one line per pass");
assert.match(log[0], /fix-done fix-ok-0001 batches=1 segments=2 changed=2 ms=\d+/);
assert.match(log[1], /fix-failed fix-ko-0001 batch=1 of=1/);
assert.ok(!log.join("\n").includes("Dupont") && !log.join("\n").includes("texte brut"), "never the transcribed text");

fs.rmSync(tmp, { recursive: true, force: true });
console.log("transcribe-fix: ok");
process.exit(0);
}

main().catch((e) => { console.error(e); process.exit(1); });
