// Draws the icons of the Tauri host: Jarvis's sphere of petals (same colours and geometry as public/sphere.js),
// on a transparent background. Small sizes get fewer, bigger petals, or they blur into a violet disc.
// No image library: the ICO and the PNGs are written by hand. Usage: node rust/scripts/make-icons.js
const fs = require("fs");
const path = require("path");
const zlib = require("zlib");

const dir = path.join(__dirname, "..", "crates", "jarvis-tauri", "icons");
const STOPS = [[0, [108, 63, 232]], [0.45, [176, 76, 214]], [0.72, [236, 96, 142]], [1, [255, 146, 64]]];
function grad(t) {
  t = Math.max(0, Math.min(1, t));
  const i = Math.max(1, STOPS.findIndex(([s]) => t <= s));
  const [t0, a] = STOPS[i - 1], [t1, b] = STOPS[i], k = (t - t0) / (t1 - t0);
  return a.map((c, j) => c + (b[j] - c) * k);
}

// [petals, petal length as a share of the radius] for an icon of this size
const detail = (size) => size <= 20 ? [26, 0.27] : size <= 32 ? [44, 0.2] : size <= 64 ? [80, 0.15] : [170, 0.1];

function petals(size) {
  const [n, length] = detail(size);
  const R = size * 0.43, rotY = 0.6, rotX = 0.38, golden = Math.PI * (3 - Math.sqrt(5));
  const list = [];
  for (let i = 0; i < n; i++) {
    const y = 1 - (i / (n - 1)) * 2, r = Math.sqrt(1 - y * y), x = Math.cos(golden * i) * r, z = Math.sin(golden * i) * r;
    const rx = x * Math.cos(rotY) + z * Math.sin(rotY), rz = -x * Math.sin(rotY) + z * Math.cos(rotY);
    const ry = y * Math.cos(rotX) - rz * Math.sin(rotX), depth = y * Math.sin(rotX) + rz * Math.cos(rotX);
    const persp = 1 / (1 + depth / 3.2), ux = rx * persp, uy = ry * persp;
    const front = Math.max(0, Math.min(1, 0.5 - depth / 2)), rim = Math.min(1, Math.hypot(ux, uy));
    const len = R * length * persp * (0.5 + 0.6 * rim);
    list.push({
      depth, x: size / 2 + ux * R * 0.95, y: size / 2 + uy * R * 0.95, angle: Math.atan2(uy, ux),
      len, wid: len * 0.42 * (0.6 + 0.4 * Math.abs(depth)),
      alpha: (0.15 + 0.85 * front) * (0.4 + 0.6 * rim * rim), color: grad(0.5 + 0.7 * (ux - uy) / 2),
    });
  }
  return list.sort((a, b) => b.depth - a.depth);
}

// RGBA pixels, each one averaged over 6 x 6 points
function draw(size) {
  const list = petals(size), out = Buffer.alloc(size * size * 4), N = 6;
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const near = list.filter((p) => Math.hypot(p.x - x - 0.5, p.y - y - 0.5) < p.len + 1);
    let R = 0, G = 0, B = 0, A = 0;   // premultiplied sums
    for (let s = 0; s < N * N; s++) {
      const px = x + ((s % N) + 0.5) / N, py = y + (Math.floor(s / N) + 0.5) / N;
      let r = 0, g = 0, b = 0, a = 0;
      for (const p of near) {
        const dx = px - p.x, dy = py - p.y, c = Math.cos(p.angle), d = Math.sin(p.angle);
        const u = (dx * c + dy * d) / p.len, v = (-dx * d + dy * c) / p.wid;
        if (u * u + v * v > 1) continue;
        r = p.color[0] * p.alpha + r * (1 - p.alpha); g = p.color[1] * p.alpha + g * (1 - p.alpha);
        b = p.color[2] * p.alpha + b * (1 - p.alpha); a = p.alpha + a * (1 - p.alpha);
      }
      R += r; G += g; B += b; A += a;
    }
    if (A > 0) out.set([R / A, G / A, B / A, (A / (N * N)) * 255].map(Math.round), (y * size + x) * 4);
  }
  return out;
}

function png(size, rgba) {
  const raw = Buffer.alloc(size * (size * 4 + 1));   // each line starts with its filter: none
  for (let y = 0; y < size; y++) rgba.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4);
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]), len = Buffer.alloc(4), crc = Buffer.alloc(4);
    len.writeUInt32BE(data.length); crc.writeUInt32BE(zlib.crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(size, 0); head.writeUInt32BE(size, 4); head.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", zlib.deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
}

// 32-bit BMP of an ICO: BGRA from the bottom line up, then an empty mask (the alpha channel rules)
function bmp(size, rgba) {
  const head = Buffer.alloc(40), px = Buffer.alloc(size * size * 4), mask = Buffer.alloc(Math.ceil(size / 32) * 4 * size);
  head.writeUInt32LE(40, 0); head.writeInt32LE(size, 4); head.writeInt32LE(size * 2, 8);
  head.writeUInt16LE(1, 12); head.writeUInt16LE(32, 14);
  for (let i = 0; i < size * size; i++) {
    const o = ((size - 1 - Math.floor(i / size)) * size + (i % size)) * 4;
    px.set([rgba[i * 4 + 2], rgba[i * 4 + 1], rgba[i * 4], rgba[i * 4 + 3]], o);
  }
  return Buffer.concat([head, px, mask]);
}

function ico(sizes) {
  const images = sizes.map((s) => (s === 256 ? png(s, draw(s)) : bmp(s, draw(s))));
  const head = Buffer.alloc(6 + 16 * sizes.length);
  head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
  let offset = head.length;
  sizes.forEach((s, i) => {
    const e = 6 + 16 * i;
    head[e] = head[e + 1] = s % 256;   // 0 means 256
    head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(images[i].length, e + 8); head.writeUInt32LE(offset, e + 12);
    offset += images[i].length;
  });
  return Buffer.concat([head, ...images]);
}

fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(dir, "icon.ico"), ico([32, 16, 20, 24, 40, 48, 64, 256]));
for (const [name, size] of [["32x32.png", 32], ["128x128.png", 128], ["256x256.png", 256], ["icon.png", 512]]) fs.writeFileSync(path.join(dir, name), png(size, draw(size)));
if (process.argv[2]) for (const s of [16, 24, 32, 48]) fs.writeFileSync(path.join(process.argv[2], `preview-${s}.png`), png(s, draw(s)));
