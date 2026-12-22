// DirectSync logo generator — flat phone-to-folder mark, navy/teal.
// Pure Node (zlib only) so icons regenerate on every build; no binary assets in git.
import { deflateSync } from "node:zlib";
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const NAVY = [10, 37, 64], TEAL = [13, 148, 136], MINT = [94, 234, 212], WHITE = [255, 255, 255], MIST = [243, 247, 250];

function crc32(buf) {
  let table = crc32.t;
  if (!table) {
    table = crc32.t = new Int32Array(256);
    for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; table[n] = c; }
  }
  let c = 0xffffffff;
  for (const b of buf) c = table[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}
function png(size, pixel) {
  const raw = Buffer.alloc(size * (size * 4 + 1));
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0;
    for (let x = 0; x < size; x++) {
      const [r, g, b, a] = pixel(x / size, y / size);
      const o = y * (size * 4 + 1) + 1 + x * 4;
      raw[o] = r; raw[o + 1] = g; raw[o + 2] = b; raw[o + 3] = a;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; ihdr[9] = 6;
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0)),
  ]);
}
const inRoundRect = (x, y, x0, y0, x1, y1, r) => {
  const cx = Math.max(x0 + r, Math.min(x, x1 - r)), cy = Math.max(y0 + r, Math.min(y, y1 - r));
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r && x >= x0 && x <= x1 && y >= y0 && y <= y1;
};
function pixel(x, y) {
  if (!inRoundRect(x, y, 0.02, 0.02, 0.98, 0.98, 0.22)) return [0, 0, 0, 0];
  let c = NAVY;
  // phone (white outline, mist screen)
  if (inRoundRect(x, y, 0.20, 0.16, 0.52, 0.78, 0.07)) c = WHITE;
  if (inRoundRect(x, y, 0.245, 0.225, 0.475, 0.68, 0.04)) c = MIST;
  if (inRoundRect(x, y, 0.325, 0.705, 0.395, 0.735, 0.015)) c = NAVY; // home bar
  // photo mountain on screen
  if (x > 0.245 && x < 0.475 && y < 0.68 && y > 0.68 - Math.max(0, 0.16 - Math.abs(x - 0.32) * 1.6) - Math.max(0, 0.11 - Math.abs(x - 0.42) * 1.8)) c = TEAL;
  if ((x - 0.415) ** 2 + (y - 0.32) ** 2 < 0.035 ** 2) c = TEAL; // sun
  // folder (teal) bottom-right
  if (inRoundRect(x, y, 0.46, 0.50, 0.70, 0.60, 0.03)) c = TEAL; // tab
  if (inRoundRect(x, y, 0.46, 0.56, 0.84, 0.86, 0.05)) c = TEAL;
  if (inRoundRect(x, y, 0.46, 0.63, 0.84, 0.86, 0.05)) c = MINT; // folder front
  // sync arrow phone -> folder
  const dx = x - 0.60, dy = y - 0.38, d = Math.hypot(dx, dy);
  if (d > 0.085 && d < 0.125 && dx > -0.02) c = MINT;
  if (inRoundRect(x, y, 0.665, 0.30, 0.745, 0.38, 0.02) && x + y > 1.02) c = MINT; // arrow head
  return [...c, 255];
}
const out = [
  ["../public/app-icon.png", 512],
  ["../src-tauri/icons/32x32.png", 32],
  ["../src-tauri/icons/128x128.png", 128],
  ["../src-tauri/icons/256x256.png", 256],
];
for (const [rel, size] of out) {
  const path = join(here, rel);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, png(size, pixel));
  console.log("wrote", rel, size);
}
// ICO with embedded PNGs
const sizes = [32, 48, 256];
const images = sizes.map((s) => png(s, pixel));
const header = Buffer.alloc(6 + sizes.length * 16);
header.writeUInt16LE(0, 0); header.writeUInt16LE(1, 2); header.writeUInt16LE(sizes.length, 4);
let offset = header.length;
sizes.forEach((s, i) => {
  const o = 6 + i * 16;
  header[o] = s >= 256 ? 0 : s; header[o + 1] = s >= 256 ? 0 : s;
  header.writeUInt16LE(1, o + 4); header.writeUInt16LE(32, o + 6);
  header.writeUInt32LE(images[i].length, o + 8); header.writeUInt32LE(offset, o + 12);
  offset += images[i].length;
});
writeFileSync(join(here, "../src-tauri/icons/icon.ico"), Buffer.concat([header, ...images]));
console.log("wrote icon.ico");
