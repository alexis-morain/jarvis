// A frame that shows untrusted content must stay enclosed: never the app's origin, and no message from a
// frame is listened to.
const assert = require("assert"), fs = require("fs"), path = require("path");
const pub = path.join(__dirname, "..", "public");
for (const name of fs.readdirSync(pub)) {
  if (!name.endsWith(".js") || name.startsWith("xterm")) continue;
  const code = fs.readFileSync(path.join(pub, name), "utf8");
  for (const [, value] of code.matchAll(/setAttribute\("sandbox", "([^"]*)"\)/g)) assert(["", "allow-scripts"].includes(value), `${name} : sandbox "${value}"`);
  assert(!/(window\.on|[^.\w]on)message\s*=|window\.addEventListener\(\s*["']message["']/.test(code), `${name} : écoute des messages`);
}
console.log("enclosed-frames ok");
