// Generates a placeholder icon for the Tauri host: a rounded purple square with a lighter dot.
// No image library: the ICO (32x32, 32-bit) and the PNGs are written by hand.
const fs = require("fs");
const path = require("path");

const dir = path.join(__dirname, "..", "crates", "jarvis-tauri", "icons");
fs.mkdirSync(dir, { recursive: true });

const S = 32;
function pixel(x, y) {
  const dx = x - 15.5, dy = y - 15.5;
  const r = Math.sqrt(dx * dx + dy * dy);
  if (r > 15) return [0, 0, 0, 0];
  // a purple disc, lighter in the middle
  const t = 1 - r / 15;
  return [Math.round(90 + 120 * t), Math.round(70 + 90 * t), Math.round(200 + 55 * t), 255];
}

// --- ICO (32-bit BGRA, bottom-up, then the AND mask) ---
const xor = Buffer.alloc(S * S * 4);
for (let y = 0; y < S; y++) {
  for (let x = 0; x < S; x++) {
    const [r, g, b, a] = pixel(x, y);
    const o = ((S - 1 - y) * S + x) * 4; // bottom-up
    xor[o] = b; xor[o + 1] = g; xor[o + 2] = r; xor[o + 3] = a;
  }
}
const and = Buffer.alloc((S * S) / 8); // opaque everywhere (the alpha channel rules)
const bmpHeader = Buffer.alloc(40);
bmpHeader.writeUInt32LE(40, 0);
bmpHeader.writeInt32LE(S, 4);
bmpHeader.writeInt32LE(S * 2, 8); // height doubled: XOR + AND
bmpHeader.writeUInt16LE(1, 12);
bmpHeader.writeUInt16LE(32, 14);
const image = Buffer.concat([bmpHeader, xor, and]);

const icondir = Buffer.alloc(6);
icondir.writeUInt16LE(0, 0);
icondir.writeUInt16LE(1, 2); // icon
icondir.writeUInt16LE(1, 4); // one image
const entry = Buffer.alloc(16);
entry[0] = S; entry[1] = S; entry[2] = 0; entry[3] = 0;
entry.writeUInt16LE(1, 4);
entry.writeUInt16LE(32, 6);
entry.writeUInt32LE(image.length, 8);
entry.writeUInt32LE(22, 12);
fs.writeFileSync(path.join(dir, "icon.ico"), Buffer.concat([icondir, entry, image]));

// --- PNG (a real zlib stream, so the other sizes are valid files) ---
const zlib = require("zlib");
function png(size) {
  const raw = Buffer.alloc(size * (size * 4 + 1));
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0; // filter: none
    for (let x = 0; x < size; x++) {
      const [r, g, b, a] = pixel(Math.floor((x * S) / size), Math.floor((y * S) / size));
      const o = y * (size * 4 + 1) + 1 + x * 4;
      raw[o] = r; raw[o + 1] = g; raw[o + 2] = b; raw[o + 3] = a;
    }
  }
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length, 0);
    const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body) >>> 0, 0);
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", zlib.deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
function crc32(buf) {
  let c = ~0;
  for (const b of buf) {
    c ^= b;
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return ~c;
}
for (const size of [32, 128, 256]) {
  fs.writeFileSync(path.join(dir, `${size}x${size}.png`), png(size));
}
fs.writeFileSync(path.join(dir, "icon.png"), png(256));
console.log("icons written to", dir);
