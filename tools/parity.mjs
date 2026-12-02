// Check that the WebAssembly build prints exactly what the native interpreter prints.
//
// Every test in interpreter/tests and every example in interpreter/examples runs twice: once
// through the native binary, the way run_tests.py runs it, and once through web-wasm/pkg.
// Each lab's manifest.json picks the mode, from the flag it passes to ./run. stdout, stderr
// and the exit code must match byte for byte. hustle.trap reads examples/orders.txt as its
// input; everything else gets an empty one.
//
// The module carries the browser's limits (LIMITS in web-wasm/src/lib.rs): calls stop at
// 544 KB of the module's stack, about 425 deep, and nesting at 200 levels, where the command
// line allows 256 MB and 10,000. The few tests that go past those are listed in BROWSER_LIMITS
// below. Each must end with the browser's own error instead, and nothing else may differ.
//
// The module runs in workers whose engine stack is about as small as a browser's, so a test
// that would overflow it in a page, instead of stopping at those limits, fails here too.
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
// a browser worker's engine stack is about 1 MB
const ENGINE_STACK_MB = 1;
const WORKERS = Math.max(2, Math.min(8, availableParallelism() - 1));

// the tests that go past the browser's limits, with why. "nesting" ones must be rejected with
// the parser's browser-limit error and print nothing; "calls" ones must print what the native
// run printed up to that point, then stop with a stack overflow
const NESTING = "nests deeper than the browser's 200 levels";
const NESTING_ERROR = "checks the error past 10,000 levels, which the browser gives at 200";
const BROWSER_LIMITS = {
  "tests/lab3/errors/syntax/nesting_comparison_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_equality_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_factor_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_grows_through_group.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_parens_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_right_operand_counts.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_term_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/errors/syntax/nesting_unary_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab3/nesting/chain_at_limit.trap": ["nesting", NESTING],
  "tests/lab3/nesting/limit_is_per_statement.trap": ["nesting", NESTING],
  "tests/lab3/nesting/parens_at_limit.trap": ["nesting", NESTING],
  "tests/lab3/nesting/siblings_do_not_add_up.trap": ["nesting", NESTING],
  "tests/lab3/nesting/unary_at_limit.trap": ["nesting", NESTING],
  "tests/lab4/assignment/chain_at_limit.trap": ["nesting", NESTING],
  "tests/lab4/errors/syntax/nesting_assignment_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab4/errors/syntax/nesting_blocks_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab4/scopes/blocks_at_limit.trap": ["nesting", NESTING],
  "tests/lab5/errors/syntax/nesting_call_arguments_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab5/errors/syntax/nesting_call_chain_over_limit.trap": ["nesting", NESTING_ERROR],
  "tests/lab5/functions/recursion.trap": ["calls", "recurses 10,000 calls deep, past the browser's call limit"],
  "tests/lab5/nesting/call_arguments_at_limit.trap": ["nesting", NESTING],
  "tests/lab5/nesting/call_chain_at_limit.trap": ["nesting", NESTING],
};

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
  const expected = [];
  const counts = {};

  async function lane(wasm) {
    while (next < cases.length) {
      const item = cases[next++];
      const [native, web] = await Promise.all([runNative(item), wasm.run(item)]);
      counts[item.group] = (counts[item.group] ?? 0) + 1;
      const limit = BROWSER_LIMITS[item.file];
      const problems = limit ? stopsAtLimit(limit[0], native, web) : compare(native, web);
      if (problems.length > 0) failures.push({ item, problems });
      else if (limit) expected.push({ item, why: limit[1] });
    }
  }
  await Promise.all(pool.map(lane));
  pool.forEach((wasm) => wasm.close());

  const missing = Object.keys(BROWSER_LIMITS).filter((file) => !cases.some((item) => item.file === file));
  for (const file of missing) failures.push({ item: { file, mode: "listed" }, problems: ["listed in BROWSER_LIMITS, but there is no such test"] });

  expected.sort((a, b) => a.item.file.localeCompare(b.item.file));
  console.log(`Expected differences, from the browser's limits (${expected.length}):`);
  for (const { item, why } of expected) console.log(`  ${item.file}: ${why}`);
  for (const { item, problems } of failures) {
    console.log(`DIFFERS ${item.file} (${item.mode})`);
    for (const problem of problems) console.log(`  ${problem}`);
  }
  const summary = Object.entries(counts).sort().map(([group, n]) => `${group} ${n}`).join(", ");
  const same = cases.length - failures.length - expected.length;
  console.log(`${same}/${cases.length} files match, ${expected.length} stop at the browser's limits as expected (${summary})`);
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

// a test past the browser's limits: the wasm run must end with the browser's own error, after
// printing what the native run printed up to there. one that matches outright is a problem too,
// so the list never keeps a test that no longer needs to be on it
function stopsAtLimit(kind, native, web) {
  if (web.trap) return [`wasm threw: ${web.trap}`];
  if (compare(native, web).length === 0) return ["listed in BROWSER_LIMITS, but matches the native run"];
  const stdout = Buffer.from(web.stdout, "utf8");
  const problems = [];
  if (kind === "nesting") {
    if (web.exit !== 65) problems.push(`exit: expected 65, wasm ${web.exit}`);
    if (stdout.length > 0) problems.push(`stdout: expected nothing, wasm ${JSON.stringify(web.stdout.slice(0, 60))}`);
    if (!/nested too deeply \(limit is \d+ levels in the browser\)\.\n/.test(web.stderr)) {
      problems.push(`stderr: expected the browser's nesting error, wasm ${JSON.stringify(web.stderr.slice(0, 120))}`);
    }
  } else {
    if (web.exit !== 70) problems.push(`exit: expected 70, wasm ${web.exit}`);
    if (!native.stdout.subarray(0, stdout.length).equals(stdout)) {
      problems.push(`stdout: expected the start of the native output, wasm differs at byte ${firstDifference(native.stdout, stdout)}`);
    }
    if (!/^\[line \d+\] Runtime error: Stack overflow\.\n$/.test(web.stderr)) {
      problems.push(`stderr: expected a stack overflow, wasm ${JSON.stringify(web.stderr.slice(0, 120))}`);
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
