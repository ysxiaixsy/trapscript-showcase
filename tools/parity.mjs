// Check that the WebAssembly build prints exactly what the native interpreter prints.
//
// Every test in interpreter/tests and every example in interpreter/examples runs twice: once
// through the native binary, the way run_tests.py runs it, and once through web-wasm/pkg.
// Each lab's manifest.json picks the mode, from the flag it passes to ./run. stdout, stderr
// and the exit code must match byte for byte. hustle.trap reads examples/orders.txt as its
// input; everything else gets an empty one.
//
// The module's own stack is 32 MB (web-wasm/src/stack.rs), and the JavaScript engine's stack
// grows about as fast beside it. Node's default engine stack is under 1 MB, so the module runs
// in workers with a bigger one: otherwise the deepest tests would end in a RangeError.
//
// Usage: npm run parity      (builds both, then runs this)

import { spawn } from "node:child_process";
import { existsSync, openSync, closeSync, readdirSync, readFileSync, statSync } from "node:fs";
import { availableParallelism } from "node:os";
import { join, dirname, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const INTERPRETER = join(ROOT, "interpreter");
const PKG = join(ROOT, "web-wasm", "pkg");
const NATIVE = join(INTERPRETER, "target", "release",
  process.platform === "win32" ? "cmsc-124-rust.exe" : "cmsc-124-rust");
const ENGINE_STACK_MB = 64;
const WORKERS = Math.max(2, Math.min(8, availableParallelism() - 1));

// the mode for each flag a manifest can pass to ./run
const MODES = { "": "run", "--eval": "eval", "--tokenize": "tokens", "--parse": "tree" };

async function main() {
  for (const [what, path] of [["native binary", NATIVE], ["wasm package", join(PKG, "trapscript_web.js")]]) {
    if (!existsSync(path)) {
      console.error(`Missing the ${what} at ${relative(ROOT, path)}: run npm run parity, which builds both.`);
      process.exit(1);
    }
  }

  const cases = collectCases();
  const pool = Array.from({ length: WORKERS }, () => new Pool());
  let next = 0;
  const failures = [];
  const counts = {};

  async function lane(wasm) {
    while (next < cases.length) {
      const item = cases[next++];
      const [native, web] = await Promise.all([runNative(item), wasm.run(item)]);
      counts[item.group] = (counts[item.group] ?? 0) + 1;
      const problems = compare(native, web);
      if (problems.length > 0) failures.push({ item, problems });
    }
  }
  await Promise.all(pool.map(lane));
  pool.forEach((wasm) => wasm.close());

  for (const { item, problems } of failures) {
    console.log(`DIFFERS ${item.file} (${item.mode})`);
    for (const problem of problems) console.log(`  ${problem}`);
  }
  const summary = Object.entries(counts).sort().map(([group, n]) => `${group} ${n}`).join(", ");
  console.log(`${cases.length - failures.length}/${cases.length} files match (${summary})`);
  process.exit(failures.length === 0 ? 0 : 1);
}

// every test file, in the mode its lab's manifest runs it in, then every example
function collectCases() {
  const cases = [];
  const tests = join(INTERPRETER, "tests");
  for (const lab of readdirSync(tests).sort()) {
    const manifest = JSON.parse(readFileSync(join(tests, lab, "manifest.json"), "utf8"));
    const mode = MODES[manifest.flag ?? ""];
    if (mode === undefined) throw new Error(`${lab}: no wasm mode for the flag ${manifest.flag}`);
    for (const file of walk(join(tests, lab)).filter((f) => f.endsWith(manifest.ext))) {
      cases.push({ group: lab, file: relative(INTERPRETER, file).replaceAll("\\", "/"), mode, flag: manifest.flag, input: null });
    }
  }
  for (const file of walk(join(INTERPRETER, "examples")).filter((f) => f.endsWith(".trap"))) {
    const input = file.endsWith("hustle.trap") ? join(INTERPRETER, "examples", "orders.txt") : null;
    cases.push({ group: "examples", file: relative(INTERPRETER, file).replaceAll("\\", "/"), mode: "run", flag: undefined, input });
  }
  return cases;
}

function walk(dir) {
  return readdirSync(dir).sort().flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? walk(path) : [path];
  });
}

// the native binary, from the interpreter folder as run_tests.py runs it, with the input
// file (or nothing) on standard input
function runNative({ file, flag, input }) {
  return new Promise((resolve, reject) => {
    const stdin = input ? openSync(input, "r") : "ignore";
    const child = spawn(NATIVE, flag ? [flag, file] : [file], { cwd: INTERPRETER, stdio: [stdin, "pipe", "pipe"] });
    if (typeof stdin === "number") closeSync(stdin);
    const stdout = [];
    const stderr = [];
    child.stdout.on("data", (chunk) => stdout.push(chunk));
    child.stderr.on("data", (chunk) => stderr.push(chunk));
    child.on("error", reject);
    child.on("close", (exit) => resolve({ stdout: Buffer.concat(stdout), stderr: Buffer.concat(stderr), exit }));
  });
}

function compare(native, web) {
  if (web.trap) return [`wasm threw: ${web.trap}`];
  const problems = [];
  if (native.exit !== web.exit) problems.push(`exit: native ${native.exit}, wasm ${web.exit}`);
  for (const stream of ["stdout", "stderr"]) {
    const ours = Buffer.from(web[stream], "utf8");
    if (!ours.equals(native[stream])) {
      const at = firstDifference(native[stream], ours);
      const show = (bytes) => JSON.stringify(bytes.subarray(Math.max(0, at - 20), at + 40).toString("utf8"));
      problems.push(`${stream} differs at byte ${at}: native ${show(native[stream])}, wasm ${show(ours)}`);
    }
  }
  return problems;
}

function firstDifference(a, b) {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return i;
}

// one worker with a module of its own. a run that throws leaves the module unusable, so the
// worker is replaced before the next run
class Pool {
  constructor() {
    this.start();
  }

  start() {
    this.worker = new Worker(new URL(import.meta.url), {
      workerData: { pkg: PKG },
      resourceLimits: { stackSizeMb: ENGINE_STACK_MB },
    });
  }

  run({ file, mode, input }) {
    const source = readFileSync(join(INTERPRETER, file), "utf8");
    const text = input ? readFileSync(input, "utf8") : "";
    return new Promise((resolve) => {
      const done = (result) => {
        this.worker.off("message", done);
        this.worker.off("error", failed);
        if (result.trap) {
          this.worker.terminate();
          this.start();
        }
        resolve(result);
      };
      const failed = (error) => done({ trap: String(error) });
      this.worker.on("message", done);
      this.worker.on("error", failed);
      this.worker.postMessage({ source, input: text, mode });
    });
  }

  close() {
    this.worker.terminate();
  }
}

async function worker() {
  const { initSync, run } = await import(pathToFileURL(join(workerData.pkg, "trapscript_web.js")).href);
  initSync({ module: readFileSync(join(workerData.pkg, "trapscript_web_bg.wasm")) });
  parentPort.on("message", ({ source, input, mode }) => {
    try {
      parentPort.postMessage(run(source, input, mode));
    } catch (error) {
      parentPort.postMessage({ trap: String(error) });
    }
  });
}

if (isMainThread) await main();
else await worker();
