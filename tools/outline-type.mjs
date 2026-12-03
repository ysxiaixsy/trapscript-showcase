// Outline fixed display strings into SVG paths.
//
// LICENSING: the two display fonts are used here only as a local build input.
// - Pricedown (Ray Larabie / Typodermic) is free to use, but its license
//   forbids embedding the font in websites (no @font-face / webfont files).
//   Outlined lettering (the glyph shapes converted to vector paths) is allowed.
// - Diploma's license is unknown, so we treat it the same way.
// Therefore the font files are NEVER copied into this repo or served: this
// script reads them from where they are installed on the dev machine and
// writes only outlined paths (no <text>, no font references) to public/type/.
//
// Usage: npm run type        (FONT_DIR=/path/to/fonts npm run type to override)

import { readFileSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import opentype from "opentype.js";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT_DIR = join(ROOT, "public", "type");
const FONT_DIR = process.env.FONT_DIR || "C:/Users/JP/AppData/Local/Microsoft/Windows/Fonts";
const SIZE = 100; // px font size the width/height attributes are expressed at
const PAD = 0.02; // padding as a fraction of the glyph-bounds height

const FONTS = {
  pricedown: "Pricedown Bl.otf",
  diploma: "Diploma.ttf",
};

const STRINGS = {
  "no-cap": "no cap",
  trapscript: "TrapScript",
  playground: "playground",
  "the-tour": "the tour",
  "try-it": "try it",
  "run-it": "run it",
  examples: "examples",
  input: "input",
  output: "output",
  gas: "gas",
  receipts: "receipts",
  "run-it-back": "run it back",
  "the-three-niches": "the three niches",
  "keywords-and-scope": "keywords and scope",
  truthiness: "truthiness",
  "no-conversion": "no conversion",
  "and-or": "&& and ||",
  "functions-and-closures": "functions and closures",
  "the-stash": "the stash",
  "keywords": "keywords",
  "the-words": "the words",
  install: "install",
  "set-it-up": "set it up",
  "the-extension": "the extension",
  "first-program": "first program",
  uninstall: "uninstall",
  "known-gaps": "known gaps",
};

function loadFont(file) {
  const path = join(FONT_DIR, file);
  if (!existsSync(path)) {
    console.error(`Font not found: ${path}\nInstall it, or set FONT_DIR to the folder that contains "${file}".`);
    process.exit(1);
  }
  const buf = readFileSync(path);
  return opentype.parse(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength));
}

const missingIn = (font, text) =>
  [...new Set(text)].filter((c) => c.trim() && font.charToGlyph(c).index === 0);

// Compact path serializer: coordinates rounded to 0.1 in absolute space, then
// emitted as relative commands (deltas between rounded points, so no drift).
const r1 = (v) => Math.round(v * 10) / 10;
function num(v, first) {
  let s = (Math.round(v * 10) / 10).toString();
  if (s === "-0") s = "0";
  s = s.replace(/^(-?)0\./, "$1.");
  return first || s[0] === "-" ? s : " " + s;
}
function nums(vals) {
  let out = "";
  vals.forEach((v, i) => {
    const s = num(v, i === 0);
    // ".5" after a number containing "." can follow without a separator
    out += i > 0 && s[1] === "." && s[0] === " " && /\.\d*$/.test(out) ? s.slice(1) : s;
  });
  return out;
}
function serialize(commands) {
  let d = "", cx = 0, cy = 0, sx = 0, sy = 0, last = "";
  for (const c of commands) {
    const emit = (cmd, vals) => {
      const body = nums(vals);
      d += cmd === last && cmd !== "m" ? (body[0] === "-" ? body : " " + body) : cmd + body;
      last = cmd === "m" ? "l" : cmd; // implicit lineto after moveto
    };
    if (c.type === "Z") { d += "z"; last = "z"; cx = sx; cy = sy; continue; }
    const x = r1(c.x), y = r1(c.y);
    if (c.type === "M") { emit("m", [x - cx, y - cy]); sx = x; sy = y; }
    else if (c.type === "L") {
      if (x === cx && y === cy) continue;
      if (y === cy) emit("h", [x - cx]);
      else if (x === cx) emit("v", [y - cy]);
      else emit("l", [x - cx, y - cy]);
    } else if (c.type === "Q") emit("q", [r1(c.x1) - cx, r1(c.y1) - cy, x - cx, y - cy]);
    else if (c.type === "C") emit("c", [r1(c.x1) - cx, r1(c.y1) - cy, r1(c.x2) - cx, r1(c.y2) - cy, x - cx, y - cy]);
    cx = x; cy = y;
  }
  return d;
}

const esc = (s) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

mkdirSync(OUT_DIR, { recursive: true });
const fonts = Object.fromEntries(Object.entries(FONTS).map(([k, f]) => [k, loadFont(f)]));
const manifest = {};
const warnings = [];
let total = 0;

for (const [slug, text] of Object.entries(STRINGS)) {
  manifest[slug] = { text };
  for (const [name, font] of Object.entries(fonts)) {
    let render = text;
    let missing = missingIn(font, render);
    if (missing.length && name === "pricedown") {
      const upper = text.toUpperCase();
      const missingUpper = missingIn(font, upper);
      if (missingUpper.length < missing.length) {
        warnings.push(`${name}/${slug}: missing ${JSON.stringify(missing.join(""))}; rendered uppercase "${upper}"`);
        render = upper;
        missing = missingUpper;
        manifest[slug][`${name}Rendered`] = upper;
      }
    }
    if (missing.length) warnings.push(`${name}/${slug}: missing glyphs ${JSON.stringify(missing.join(""))}`);

    const opts = { kerning: true };
    const bb = font.getPath(render, 0, 0, SIZE, opts).getBoundingBox();
    const pad = (bb.y2 - bb.y1) * PAD;
    const w = r1(bb.x2 - bb.x1 + 2 * pad), h = r1(bb.y2 - bb.y1 + 2 * pad);
    const path = font.getPath(render, pad - bb.x1, pad - bb.y1, SIZE, opts);
    const svg =
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="${esc(text)}">` +
      `<path fill="currentColor" d="${serialize(path.commands)}"/></svg>\n`;
    writeFileSync(join(OUT_DIR, `${slug}.${name}.svg`), svg);
    total += svg.length;
    manifest[slug][name] = { w, h };
  }
}

writeFileSync(join(OUT_DIR, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
for (const w of warnings) console.warn("WARN " + w);
console.log(`Wrote ${Object.keys(STRINGS).length * Object.keys(FONTS).length} SVGs (${total} bytes) + manifest.json to public/type/`);
