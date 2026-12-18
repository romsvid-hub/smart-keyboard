// Generates the tray / menu bar icons as PNG files without any dependencies.
//
//   node scripts/gen-tray-icons.mjs
//
// Output (src-tauri/icons/tray/):
//   template.png          macOS menu bar, active (black + alpha, drawn as a template image)
//   template-paused.png   macOS menu bar, paused (keyboard crossed out)
//   color.png             Windows tray, active
//   color-paused.png      Windows tray, paused (gray, crossed out)

import { writeFileSync, mkdirSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const OUT = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "icons", "tray");
const SS = 4; // supersampling factor per axis

// ---------- geometry helpers (coordinates in a 36x36 design grid) ----------

function inRoundRect(x, y, r) {
  const { x0, y0, x1, y1, rad } = r;
  if (x < x0 || x > x1 || y < y0 || y > y1) return false;
  const cx = Math.min(Math.max(x, x0 + rad), x1 - rad);
  const cy = Math.min(Math.max(y, y0 + rad), y1 - rad);
  return (x - cx) ** 2 + (y - cy) ** 2 <= rad * rad;
}

function distToSegment(x, y, [ax, ay, bx, by]) {
  const dx = bx - ax;
  const dy = by - ay;
  const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)));
  return Math.hypot(x - (ax + t * dx), y - (ay + t * dy));
}

const body = { x0: 2.5, y0: 8, x1: 33.5, y1: 28, rad: 4.5 };
const stroke = 2.4;
const bodyInner = {
  x0: body.x0 + stroke,
  y0: body.y0 + stroke,
  x1: body.x1 - stroke,
  y1: body.y1 - stroke,
  rad: body.rad - stroke,
};
const key = (x, y, w = 3.6, h = 3.4) => ({ x0: x, y0: y, x1: x + w, y1: y + h, rad: 0.9 });
const keys = [
  key(7, 12.4), key(12.2, 12.4), key(17.4, 12.4), key(22.6, 12.4), // row 1
  key(9.6, 17.2), key(14.8, 17.2), key(20, 17.2), // row 2
  key(11, 21.8, 14, 2.8), // space bar
];
const slash = [5, 33, 31, 3];
const slashWidth = 2.6;
const slashGap = 1.6;

// Returns alpha 0..1 for the template (monochrome) glyph at design coords.
function templateAlpha(x, y, paused) {
  if (paused) {
    const d = distToSegment(x, y, slash);
    if (d <= slashWidth / 2) return 1;
    if (d <= slashWidth / 2 + slashGap) return 0;
  }
  const inBodyRing = inRoundRect(x, y, body) && !inRoundRect(x, y, bodyInner);
  if (inBodyRing) return 1;
  return keys.some((k) => inRoundRect(x, y, k)) ? 1 : 0;
}

// Returns [r,g,b,a] 0..255 for the colored Windows tray icon.
function colorPixel(x, y, paused) {
  const bg = { x0: 1, y0: 1, x1: 35, y1: 35, rad: 8 };
  if (!inRoundRect(x, y, bg)) return [0, 0, 0, 0];
  if (paused) {
    const d = distToSegment(x, y, slash);
    if (d <= slashWidth / 2) return [230, 233, 238, 255];
    if (d <= slashWidth / 2 + slashGap) return [70, 74, 82, 255];
  }
  const fill = paused ? [70, 74, 82, 255] : [36, 40, 49, 255];
  const keyColor = paused ? [150, 154, 162, 255] : [233, 236, 242, 255];
  const accent = paused ? keyColor : [76, 157, 255, 255];
  // Bigger keys for legibility at 16-32 px.
  const big = [
    [{ x0: 6, y0: 10, x1: 12, y1: 16, rad: 1.6 }, keyColor],
    [{ x0: 13.5, y0: 10, x1: 19.5, y1: 16, rad: 1.6 }, accent],
    [{ x0: 21, y0: 10, x1: 30, y1: 16, rad: 1.6 }, keyColor],
    [{ x0: 6, y0: 18, x1: 15, y1: 24, rad: 1.6 }, keyColor],
    [{ x0: 16.5, y0: 18, x1: 22.5, y1: 24, rad: 1.6 }, keyColor],
    [{ x0: 24, y0: 18, x1: 30, y1: 24, rad: 1.6 }, keyColor],
    [{ x0: 10, y0: 26, x1: 26, y1: 29.5, rad: 1.6 }, keyColor],
  ];
  for (const [r, c] of big) if (inRoundRect(x, y, r)) return c;
  return fill;
}

// ---------- rasterizer ----------

function render(size, sample) {
  const px = new Uint8Array(size * size * 4);
  const scale = 36 / size;
  for (let py = 0; py < size; py++) {
    for (let pxi = 0; pxi < size; pxi++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = 0; sy < SS; sy++) {
        for (let sx = 0; sx < SS; sx++) {
          const x = (pxi + (sx + 0.5) / SS) * scale;
          const y = (py + (sy + 0.5) / SS) * scale;
          const [cr, cg, cb, ca] = sample(x, y);
          // premultiplied accumulation
          r += cr * ca; g += cg * ca; b += cb * ca; a += ca;
        }
      }
      const i = (py * size + pxi) * 4;
      const n = SS * SS;
      px[i + 3] = Math.round(a / n);
      if (a > 0) {
        px[i] = Math.round(r / a);
        px[i + 1] = Math.round(g / a);
        px[i + 2] = Math.round(b / a);
      }
    }
  }
  return px;
}

// ---------- PNG encoder ----------

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td) >>> 0);
  return Buffer.concat([len, td, crc]);
}

function png(size, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0; // filter: none
    Buffer.from(rgba.buffer, y * size * 4, size * 4).copy(raw, y * (size * 4 + 1) + 1);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

mkdirSync(OUT, { recursive: true });
const outputs = [
  ["template.png", 36, (x, y) => [0, 0, 0, templateAlpha(x, y, false) * 255]],
  ["template-paused.png", 36, (x, y) => [0, 0, 0, templateAlpha(x, y, true) * 255]],
  ["color.png", 32, (x, y) => colorPixel(x, y, false)],
  ["color-paused.png", 32, (x, y) => colorPixel(x, y, true)],
];
for (const [name, size, sample] of outputs) {
  writeFileSync(join(OUT, name), png(size, render(size, sample)));
  console.log("wrote", join("src-tauri/icons/tray", name));
}
