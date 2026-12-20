// Compares the Node server and the Rust server on the same fixtures with isolated data folders.
// Run: node rust/scripts/parity.js [path/to/jarvis-server]
const assert = require("assert");
const fs = require("fs");
const http = require("http");
const net = require("net");
const os = require("os");
const path = require("path");
const { spawn } = require("child_process");

const ROOT = path.resolve(__dirname, "..", "..");
const defaultBin = path.join(ROOT, "rust", "target", "debug", process.platform === "win32" ? "jarvis-server.exe" : "jarvis-server");
let rustBin = path.resolve(process.argv[2] || defaultBin);
if (!fs.existsSync(rustBin) && fs.existsSync(rustBin + ".exe")) rustBin += ".exe";
assert(fs.existsSync(rustBin), `Rust binary not found: ${rustBin}`);

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.on("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
  });
}

function request(port, method, urlPath, options = {}) {
  return new Promise((resolve, reject) => {
    const headers = { Host: options.host || `127.0.0.1:${port}`, ...(options.headers || {}) };
    if (options.origin) headers.Origin = options.origin;
    let body = null;
    if (options.body !== undefined) {
      body = Buffer.isBuffer(options.body)
        ? options.body
        : Buffer.from(typeof options.body === "string" ? options.body : JSON.stringify(options.body));
      if (!Object.keys(headers).some((k) => k.toLowerCase() === "content-type")) headers["Content-Type"] = "application/json";
      headers["Content-Length"] = body.length;
    }
    const req = http.request(
      { host: "127.0.0.1", port, method, path: urlPath, headers, setHost: false },
      (res) => {
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () =>
          resolve({
            status: res.statusCode,
            headers: res.headers,
            body: Buffer.concat(chunks),
          })
        );
      }
    );
    req.on("error", reject);
    if (body) req.write(body);
    req.end();
  });
}

async function waitReady(port, proc, name) {
  const started = Date.now();
  let stderr = "";
  proc.stderr.on("data", (c) => (stderr += c));
  proc.stdout.on("data", () => {});
  while (Date.now() - started < 20000) {
    if (proc.exitCode !== null) throw new Error(`${name} exited early (${proc.exitCode}): ${stderr}`);
    try {
      const res = await request(port, "GET", "/");
      if (res.status === 200) return;
    } catch (_) {}
    await sleep(100);
  }
  throw new Error(`${name} did not start in time: ${stderr}`);
}

function writeData(dir, name, content) {
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, name), content, "utf8");
}

let checks = 0;

function sameMeta(a, b, label) {
  assert.strictEqual(a.status, b.status, `${label}: status`);
  for (const key of ["content-type", "cache-control"]) {
    assert.strictEqual(a.headers[key], b.headers[key], `${label}: ${key}`);
  }
}

async function compare(fixture, method, urlPath, options = {}) {
  const label = `${method} ${urlPath}${options.name ? ` (${options.name})` : ""}`;
  const nodeReq = request(fixture.node.port, method, urlPath, {
    ...options,
    origin: options.origin === true ? `http://127.0.0.1:${fixture.node.port}` : options.origin,
  });
  const rustReq = request(fixture.rust.port, method, urlPath, {
    ...options,
    origin: options.origin === true ? `http://127.0.0.1:${fixture.rust.port}` : options.origin,
  });
  const [nodeRes, rustRes] = await Promise.all([nodeReq, rustReq]);
  sameMeta(nodeRes, rustRes, label);
  if (options.json) {
    assert.deepStrictEqual(
      JSON.parse(rustRes.body.toString("utf8") || "null"),
      JSON.parse(nodeRes.body.toString("utf8") || "null"),
      `${label}: JSON body`
    );
  } else {
    assert.deepStrictEqual(rustRes.body, nodeRes.body, `${label}: body`);
  }
  checks++;
  return { node: nodeRes, rust: rustRes };
}

async function main() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-rust-parity-"));
  const dataNode = path.join(tmp, "node");
  const dataRust = path.join(tmp, "rust");
  fs.mkdirSync(dataNode);
  fs.mkdirSync(dataRust);

  const portNode = await freePort();
  const portRust = await freePort();
  const publicDir = path.join(ROOT, "public");
  const nodeProc = spawn(process.execPath, ["server.js"], {
    cwd: ROOT,
    env: { ...process.env, JARVIS_PORT: String(portNode), JARVIS_DATA: dataNode },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const rustProc = spawn(rustBin, [], {
    cwd: ROOT,
    env: {
      ...process.env,
      JARVIS_PORT: String(portRust),
      JARVIS_DATA: dataRust,
      JARVIS_PUBLIC: publicDir,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });

  try {
    await Promise.all([waitReady(portNode, nodeProc, "Node"), waitReady(portRust, rustProc, "Rust")]);
    const fixture = {
      node: { port: portNode, data: dataNode },
      rust: { port: portRust, data: dataRust },
    };

    // Empty data folder: status, dictionary, static files, 404 and path traversal.
    await compare(fixture, "GET", "/api/status", { json: true });
    await compare(fixture, "GET", "/api/dictionary", { json: true });
    await compare(fixture, "GET", "/");
    await compare(fixture, "GET", "/index.html");
    await compare(fixture, "GET", "/app.js");
    await compare(fixture, "GET", "/missing");
    await compare(fixture, "GET", "/..%2fserver.js");
    await compare(fixture, "GET", "/api/unknown");
    await compare(fixture, "POST", "/api/status");

    // Host and Origin guards.
    await compare(fixture, "GET", "/api/status", { host: "evil.test" });
    await compare(fixture, "PUT", "/api/dictionary", { origin: "http://evil.test", body: { words: ["x"] } });

    // Dictionary write, file content and read back.
    const payload = {
      words: [" Notion ", "notion", "", "RGPD", "Été"],
      snippets: [
        { trigger: "Mon  Lien", text: "https://exemple.fr/a?b=1&c=$" },
        { trigger: "mon lien", text: "dup" },
        { trigger: "?!", text: "no word" },
        { trigger: "vide", text: "  " },
      ],
    };
    await compare(fixture, "PUT", "/api/dictionary", { origin: true, body: payload, json: true });
    assert.strictEqual(
      fs.readFileSync(path.join(dataRust, "dictionnaire.json"), "utf8"),
      fs.readFileSync(path.join(dataNode, "dictionnaire.json"), "utf8"),
      "dictionnaire.json content"
    );
    await compare(fixture, "GET", "/api/dictionary", { json: true });
    await compare(fixture, "PUT", "/api/dictionary", { origin: true, body: "{bad", name: "invalid JSON" });
    await compare(fixture, "PUT", "/api/dictionary", { origin: true, body: "", json: true, name: "empty body" });

    // MES_CLES.txt parsing and status when a Gemini key is present.
    const keys = "\ufeff# private\nGEMINI_API_KEY = \"abc\"\r\nEMPTY=\n";
    writeData(dataNode, "MES_CLES.txt", keys);
    writeData(dataRust, "MES_CLES.txt", keys);
    await compare(fixture, "GET", "/api/status", { json: true, name: "gemini key" });

    // Legacy provider fields and saved dialogue chain.
    writeData(dataNode, "MES_CLES.txt", "GROQ_API_KEY=gsk_test\n");
    writeData(dataRust, "MES_CLES.txt", "GROQ_API_KEY=gsk_test\n");
    const legacy = JSON.stringify({ provider: "groq", model: "auto" });
    writeData(dataNode, "reglages.json", legacy);
    writeData(dataRust, "reglages.json", legacy);
    await compare(fixture, "GET", "/api/status", { json: true, name: "legacy groq" });

    const chain = JSON.stringify({ provider: "gemini", chains: { dialogue: [{ provider: "openai", model: "gpt-test" }] } });
    writeData(dataNode, "reglages.json", chain);
    writeData(dataRust, "reglages.json", chain);
    await compare(fixture, "GET", "/api/status", { json: true, name: "saved chain without key" });
    writeData(dataNode, "MES_CLES.txt", "OPENAI_API_KEY=sk-test\n");
    writeData(dataRust, "MES_CLES.txt", "OPENAI_API_KEY=sk-test\n");
    await compare(fixture, "GET", "/api/status", { json: true, name: "saved chain with key" });

    console.log(`parity ok (${checks} checks)`);
  } finally {
    for (const p of [nodeProc, rustProc]) {
      if (p.exitCode === null) p.kill();
    }
    await sleep(150);
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
