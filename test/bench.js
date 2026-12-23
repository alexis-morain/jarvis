// scripts/bench.js against a stand-in server: what it measures, what it writes, what it never writes.
const assert = require("assert");
const fs = require("fs"), os = require("os"), path = require("path");
const { spawn, spawnSync } = require("child_process");
const { stats, minuteOfAudio, parseArgs, table } = require("../scripts/bench.js");

// median, spread and stability (three runs within 20 % of the median)
assert.deepStrictEqual(stats([100, 110, 90]), { median: 100, min: 90, max: 110, stable: true });
assert.deepStrictEqual(stats([100, 200, 90]), { median: 100, min: 90, max: 200, stable: false });
assert.deepStrictEqual(stats([10, 20]), { median: 15, min: 10, max: 20, stable: false });
assert.strictEqual(stats([100, 100]).stable, false, "two runs prove nothing");
assert.strictEqual(stats([]), null);

// two chunks of 30 s, 16 kHz mono 16 bits, whatever the length of the sample
const wav = (samples) => {
  const h = Buffer.alloc(44);
  h.write("RIFF", 0); h.writeUInt32LE(36 + samples * 2, 4); h.write("WAVEfmt ", 8); h.writeUInt32LE(16, 16);
  h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22); h.writeUInt32LE(16000, 24); h.writeUInt32LE(32000, 28);
  h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34); h.write("data", 36); h.writeUInt32LE(samples * 2, 40);
  return Buffer.concat([h, Buffer.alloc(samples * 2, 7)]);
};
const chunks = minuteOfAudio(wav(16000 * 11));
assert.deepStrictEqual(chunks.map((c) => c.length), [44 + 960000, 44 + 960000]);
assert.strictEqual(chunks[1].readUInt32LE(40), 960000);
assert.throws(() => minuteOfAudio(Buffer.from("not a wav")), /WAV/);
const stereo = wav(16000); stereo.writeUInt16LE(2, 22);
assert.throws(() => minuteOfAudio(stereo), /16 kHz/);

// an address may hold colons and slashes, a model too
assert.deepStrictEqual(parseArgs(["--server", "s", "--chat", "ollama:gemma4:e4b"]).chat, { provider: "ollama", model: "gemma4:e4b" });
assert.deepStrictEqual(parseArgs(["--server", "s", "--stt", "groq"]).stt, { provider: "groq", model: "" });
assert.throws(() => parseArgs(["--server", "s", "--stt", "local", "--whisper", "w"]), /local:<model>/, "Nemos would pick one, the file would not say which");
assert.throws(() => parseArgs(["--server", "s", "--stt", "local:small"]), /--whisper/);
assert.throws(() => parseArgs([]), /--server/);
assert.throws(() => parseArgs(["--server", "s", "--runs", "0"]), /--runs/);
assert.throws(() => parseArgs(["--server", "s", "--nope"]), /--nope/);
assert.throws(() => parseArgs(["--server", "s", "--chat"]), /--chat/);

assert.match(table([{ measure: "reply", engine: "ollama:x", ms: 1234, ok: true }]), /\| 1\.23 s \|/);

// the whole run; a script is not an executable on Windows, the rest was checked above
if (process.platform !== "win32") {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nemos-bench-test-"));
  try {
    const audio = path.join(tmp, "a.wav"), keys = path.join(tmp, "keys.txt");
    fs.writeFileSync(audio, wav(16000 * 11));
    fs.writeFileSync(keys, "GROQ_API_KEY=secret-value\n");
    const lines = (f) => (fs.existsSync(f) ? fs.readFileSync(f, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
    const command = (out, args) => [path.join(__dirname, "../scripts/bench.js"), "--server", path.join(__dirname, "fixtures/fake-nemos.js"), "--out", out, ...args];
    const run = (name, args, env = {}) => {
      const out = path.join(tmp, name + ".jsonl"), log = path.join(tmp, name);
      fs.mkdirSync(log);
      const r = spawnSync(process.execPath, command(out, args), { encoding: "utf8", timeout: 60000, env: { ...process.env, ...env, FAKE_LOG_DIR: log } });
      return { ...r, text: fs.existsSync(out) ? fs.readFileSync(out, "utf8") : "", lines: lines(out), requests: lines(path.join(log, "requests.jsonl")), engines: lines(path.join(log, "engines.jsonl")) };
    };

    const full = run("full", ["--stt", "groq:whisper", "--chat", "groq:llama", "--audio", audio, "--keys", keys]);
    assert.strictEqual(full.status, 0, full.stderr);
    const [head, ...rows] = full.lines;
    assert.strictEqual(head.type, "run");
    assert.strictEqual(head.version, "9.9.9");
    const count = (m) => rows.filter((r) => r.measure === m && r.ok && r.ms >= 0).length;
    for (const m of ["server-start", "note-create", "transcribe-60s", "summary", "reply"]) assert.strictEqual(count(m), 3, m);
    assert.ok(rows.filter((r) => r.measure === "transcribe-60s").every((r) => r.ms >= 60), "waits for the text, not for the answer of the route");
    assert.ok(full.requests.some((r) => r.keys), "the keys reach the server");
    for (const secret of ["secret-value", os.hostname(), os.userInfo().username, tmp]) assert.ok(!full.text.includes(secret), "in the file: " + secret);
    const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
    const nothingLeft = ({ requests, engines }, why) => {
      const folder = requests[0].data;
      assert.ok(folder.startsWith(fs.realpathSync(os.tmpdir())) || folder.startsWith(os.tmpdir()), "a folder of its own");
      assert.ok(!fs.existsSync(folder), why + ": removed with the keys it held");
      // a killed process stays listed for a moment
      for (const until = Date.now() + 5000; engines.some(alive) && Date.now() < until;) spawnSync("sleep", ["0.1"]);
      assert.ok(!engines.some(alive), why + ": an engine is still running");
    };
    assert.strictEqual(full.engines.length, 3, "one server per start measured");
    nothingLeft(full, "normal end");
    const asked = full.requests.map((r) => r.path);
    assert.strictEqual(full.requests.find((r) => r.path === "/api/settings").body.prompts.cleanMeeting, false, "no other call than the ones measured");
    assert.ok(asked.indexOf("/api/settings") < asked.indexOf("/api/meeting/retry-transcription"));

    // the engine of this computer: the one named, or nothing
    const whisper = path.join(tmp, "whisper"), model = path.join(whisper, "models", "m.bin");
    fs.mkdirSync(path.dirname(model), { recursive: true });
    fs.writeFileSync(model, "model");
    const local = run("local", ["--runs", "1", "--audio", audio, "--stt", "local:small", "--whisper", whisper]);
    assert.strictEqual(local.status, 0, local.stderr);
    assert.strictEqual(local.lines.at(-1).engine, "local:small");
    assert.strictEqual(local.requests.find((r) => r.path === "/api/settings").body.localModel, "small");
    assert.strictEqual(fs.readFileSync(model, "utf8"), "model", "the real folder is linked, never emptied");
    const other = run("other", ["--runs", "1", "--audio", audio, "--stt", "local:base", "--whisper", whisper]);
    assert.strictEqual(other.status, 1);
    assert.match(other.stderr, /base/);

    // whatever stops the server or the script, neither the keys nor an engine stay behind
    for (const how of ["killed", "exits"]) {
      const r = run(how, ["--runs", "1", "--chat", "groq:llama", "--keys", keys], { FAKE_CHAT: how });
      assert.strictEqual(r.status, 1, how);
      assert.match(r.stdout, /\| failed \|/);
      nothingLeft(r, how);
    }
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
      const log = path.join(tmp, signal), seen = () => lines(path.join(log, "requests.jsonl"));
      fs.mkdirSync(log);
      const child = spawn(process.execPath, command(path.join(log, "out.jsonl"), ["--runs", "1", "--chat", "groq:llama", "--keys", keys]),
        { stdio: "ignore", env: { ...process.env, FAKE_CHAT: "hangs", FAKE_LOG_DIR: log } });
      for (const until = Date.now() + 30000; !fs.existsSync(path.join(log, "requests.jsonl")) || !seen().some((r) => r.path === "/api/chat");) {
        assert.ok(Date.now() < until, "never asked");
        spawnSync("sleep", ["0.05"]);
      }
      child.kill(signal);
      child.kill(signal);
      for (const until = Date.now() + 5000; fs.existsSync(seen()[0].data) && Date.now() < until;) spawnSync("sleep", ["0.05"]);
      nothingLeft({ requests: seen(), engines: lines(path.join(log, "engines.jsonl")) }, signal);
    }

    // said before the measures, not after
    const nowhere = run("nowhere", ["--out", path.join(audio, "out.jsonl")]);
    assert.strictEqual(nowhere.status, 1);
    assert.strictEqual(nowhere.requests.length, 0);

    // no engine given: what needs none is still measured, nothing else is asked
    const bare = run("bare", ["--runs", "1"]);
    assert.strictEqual(bare.status, 0, bare.stderr);
    assert.deepStrictEqual(bare.lines.slice(1).map((r) => r.measure), ["server-start", "note-create"]);

    // a failed call is a line without a time, its message stays out of the file, the run says so
    const failed = run("failed", ["--chat", "groq:llama"], { FAKE_CHAT: "fail" });
    assert.strictEqual(failed.status, 1);
    assert.deepStrictEqual(failed.lines.filter((r) => r.measure === "reply").map((r) => [r.ok, r.ms === null]), [[true, false], [false, true], [false, true]]);
    assert.ok(!failed.text.includes("sk-FAKE-SECRET"));

    // a refused list would measure another engine than the one named
    const refused = run("refused", ["--chat", "groq:llama"], { FAKE_CHAINS: "refuse" });
    assert.strictEqual(refused.status, 1);
    assert.match(refused.stderr, /Aucun modèle compatible/);
    assert.ok(!refused.lines.some((r) => r.measure === "reply"));
    assert.ok(!fs.existsSync(refused.requests[0].data));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}
console.log("bench: ok");
