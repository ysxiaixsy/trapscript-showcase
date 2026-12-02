// Record what the native interpreter prints for each tour sample.
//
// The tour shows every lesson's output as static HTML, so it reads the same with
// JavaScript off. Those outputs are never typed by hand: this script runs the real
// interpreter (a release build of github.com/ysxiaixsy/cmsc-124-rust) on each sample
// and writes exactly what it printed to src/samples/recorded.json.
//
// Usage: npm run record -- <path to the cmsc-124-rust binary>
//        (or set TRAPSCRIPT_BIN)

import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const SAMPLES = join(ROOT, "src", "samples");
const OUT = join(SAMPLES, "recorded.json");

// The nine tour lessons, in order. Each runs with no input, like `./run <file>`.
const TOUR = ["scope", "truthiness", "conversion", "logic", "closure", "stash", "gas", "receipt", "deal"];

const bin = process.argv[2] || process.env.TRAPSCRIPT_BIN;
if (!bin) {
  console.error("Give the path to the cmsc-124-rust binary: npm run record -- <path>");
  process.exit(1);
}

const recorded = {};
for (const id of TOUR) {
  const file = join(SAMPLES, `${id}.trap`);
  readFileSync(file); // fail early and clearly if a sample is missing
  const r = spawnSync(bin, [file], { encoding: "utf8", input: "" });
  if (r.error) throw r.error;
  recorded[id] = { stdout: r.stdout, stderr: r.stderr, exit: r.status };
  console.log(`${id}: exit ${r.status}, ${r.stdout.split("\n").length - 1} stdout lines`);
}

writeFileSync(OUT, JSON.stringify(recorded, null, 2) + "\n");
console.log(`wrote ${OUT}`);
