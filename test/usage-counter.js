// Plain node check of usage-counter.js (#286, #365): requests per track, seconds of audio per day and per hour,
// what the service says is left (Groq's rate-limit headers), and the WAV length read by stt.js. Run: node test/usage-counter.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const usage = require("../usage-counter");
const stt = require("../stt");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-usage-"));
let t = Date.parse("2026-12-14T14:10:00Z");
const u = usage.createUsage({ dataDir: dir, now: () => t });
const whisper = { provider: "groq", model: "whisper-large-v3" };

assert.strictEqual(usage.resetMs("2m59.56s"), 179560);
assert.strictEqual(usage.resetMs("1h0m0s"), 3600000);
assert.strictEqual(usage.resetMs("n'importe quoi"), 0);
assert.strictEqual(usage.remainingOf({}, t), null);
assert.ok(usage.LIMIT_FIELDS.includes("audioSecondsHour") && usage.LIMIT_FIELDS.includes("audioSecondsDay"));
assert.deepStrictEqual(usage.cleanLimits({ audioSecondsHour: "1800", requestsDay: 0 }), { audioSecondsHour: 1800 });

// a meeting chunk: two requests (mic + PC), 30 s of audio, Groq says 58 requests are left until 3 h from now
u.record(whisper, 0, { requests: 2, audioSeconds: 30, headers: { "x-ratelimit-remaining-requests": "58", "x-ratelimit-limit-requests": "100", "x-ratelimit-reset-requests": "3h0m0s" } });
u.record(whisper, 0, { audioSeconds: 15.2 });
let row = u.today("groq", "")[0];
assert.strictEqual(row.requests, 3, "one per track");
assert.strictEqual(row.audioSeconds, 45.2);
assert.strictEqual(row.hourAudioSeconds, 45.2);
assert.deepStrictEqual(row.remaining, { requests: 58, limit: 100, resetAt: new Date(t + 3 * 3600000).toISOString() });

// the next hour: the hourly audio starts again, the day keeps counting; past its reset, the service's figure is dropped
t += 3600000;
row = u.today("groq", "")[0];
assert.strictEqual(row.hourAudioSeconds, 0);
assert.strictEqual(row.audioSeconds, 45.2);
assert.ok(row.remaining);
t += 2 * 3600000 + 1000;
assert.strictEqual(u.today("groq", "")[0].remaining, undefined);

// WAV length from its header: 16 kHz mono 16-bit = 32,000 bytes per second
const wav = Buffer.alloc(44 + 32000 * 2);
wav.write("RIFF", 0, "ascii"); wav.write("WAVE", 8, "ascii"); wav.writeUInt32LE(32000, 28);
assert.strictEqual(stt._test.wavSeconds(wav), 2);
assert.strictEqual(stt._test.wavSeconds(Buffer.from("webm")), 0);

(async () => {
  const r = await stt._test.perTrack({ mic: wav, pc: wav }, async () => ({ segments: [] }));
  assert.strictEqual(r.requests, 2);
  assert.strictEqual(r.audioSeconds, 4);
  fs.rmSync(dir, { recursive: true, force: true });
  console.log("usage-counter: ok");
})().catch((e) => { console.error(e); process.exit(1); });
