// Plain node check of #529: the rules of a computer mission (bounded to 6 rounds and 2 minutes, stopped on a
// repeated gesture, armed/disarmed in Jarvis.exe, stop reasons). Run: node test/mission.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
Object.defineProperty(process, "platform", { value: "win32" });   // before local-tools.js reads it
const mission = require("../mission");
const L = require("../local-tools");

// ---- same gesture, same signature (key order and empty fields ignored) ----
assert.strictEqual(mission.signature("pc-clavier", { action: "cliquer", numero: 2 }), mission.signature("PC-CLAVIER", { numero: 2, action: "cliquer", app: "" }));
assert.notStrictEqual(mission.signature("pc-clavier", { action: "cliquer", numero: 2 }), mission.signature("pc-clavier", { action: "cliquer", numero: 3 }));
const seq = { etapes: [{ outil: "pc-clavier", action: "cliquer", numero: 2 }] };
assert.strictEqual(mission.signature("pc-sequence", seq), mission.signature("pc-sequence", { etapes: [{ numero: 2, action: "cliquer", outil: "pc-clavier" }] }));

// ---- bounds: 6 rounds, 2 minutes, repeated gesture ----
let clock = 1000;
const m = mission.create({ now: () => clock });
const clic = (n) => ["pc-clavier", { action: "cliquer", numero: n }];
assert.strictEqual(m.allow(...clic(1)), "");
m.took(...clic(1));
assert.strictEqual(m.allow(...clic(1)), "repeat", "the same gesture twice in a row stops the mission");
assert.strictEqual(m.allow(...clic(2)), "", "another gesture goes on");
m.took(...clic(2));
m.took(...clic(1));
m.took(...clic(3));
assert.strictEqual(m.allow(...clic(4)), "");
m.took(...clic(4));
m.took(...clic(5));
assert.strictEqual(m.rounds, 6);
assert.strictEqual(m.allow(...clic(6)), "rounds", "six rounds at most");
// a mission where the same click comes back a third time (not in a row) stops too
const r = mission.create({ now: () => clock });
r.took(...clic(1));
r.took(...clic(2));
r.took(...clic(1));
r.took(...clic(3));
assert.strictEqual(r.allow(...clic(1)), "repeat", "a third identical gesture stops the mission");
// two minutes at most
const t = mission.create({ now: () => clock });
clock = 1000;
assert.strictEqual(t.allow(...clic(1)), "");
clock += mission.MAX_MS;
assert.strictEqual(t.allow(...clic(1)), "time", "two minutes at most");
assert.ok(/2 minutes/.test(mission.reasonText("time")) && /6 tours/.test(mission.reasonText("rounds")));
assert.ok(/souris/.test(mission.reasonText("paused")));
assert.ok(/vérifier/.test(mission.PROMPT) && /C'est fait/.test(mission.PROMPT), "the prompt asks for the honest ending");

// ---- local-tools: mission armed in Jarvis.exe, stop reason kept, untrusted actions run in auto ----
(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-mission-"));
  process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });
  const orders = [];
  const items = [{ n: 1, kind: "button", name: "Nouveau dossier" }, { n: 2, kind: "button", name: "Documents" }];
  L.init({ dataDir: tmp, readKeys: () => ({}), browser: null, launcherReady: () => true, toPage: () => {},
    toLauncher: (x) => { orders.push(x); setImmediate(() => L.launcherResult({ id: x.id, ...(x.cmd === "act-controls" ? { ok: true, title: "Documents", app: "explorer", list: "L1", items } : { ok: true }) })); } });
  L.save({ enabled: true, apps: [{ name: "Explorateur", exe: "explorer.exe" }], families: { screen: true, input: true, sequence: true, files: true }, approval: "auto" });

  L.setMission(true);
  assert.deepStrictEqual(orders[orders.length - 1], { cmd: "act-mission", on: true });
  L.setMission(true);
  assert.strictEqual(orders.filter((x) => x.cmd === "act-mission").length, 1, "armed once");
  L.setMission(false);
  assert.deepStrictEqual(orders[orders.length - 1], { cmd: "act-mission", on: false });

  // a proposal after reading the window runs by itself in auto, with or without untrusted flag (#529)
  const read = await L.runReads([{ local: true, tool: "pc-boutons", args: { app: "Explorateur" } }]);
  assert.ok(/Documents/.test(read.reads[0].text));
  const card = L.propose("pc-clavier", { app: "Explorateur", action: "cliquer", numero: 1 }, { untrusted: true, onScreen: true });
  assert.strictEqual(card.auto, true);
  const got = await L.autoRun(card);
  assert.ok(got && got.ok, JSON.stringify(got));

  // stop reasons: nothing since t, then the mouse pause is kept for the mission loop
  const t0 = Date.now() - 10;
  assert.strictEqual(L.wasStoppedSince(Date.now() + 1), "");
  assert.strictEqual(L.wasStoppedSince(t0), "");
  L.setMission(true);
  L.stop("souris");
  assert.strictEqual(L.wasStoppedSince(t0), "souris");
  assert.ok(L.read().enabled, "stopping does not turn computer control off");
  console.log("mission: ok");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
