// Runs TrapScript programs off the main thread. A run is synchronous inside the
// wasm, so the only way to stop a runaway program early is to terminate this
// worker; client.ts does that and starts a new one.

import { EXIT, type EnginePackage, type RunRequest, type RunResult, type WorkerReply, type WorkerRequest } from "./types";

// The worker's global scope, typed by hand: the webworker lib clashes with DOM.
const scope = self as unknown as {
  postMessage(message: WorkerReply): void;
  addEventListener(type: "message", listener: (e: MessageEvent<WorkerRequest>) => void): void;
};

// A glob instead of a plain import, so the site still builds before the
// interpreter has been compiled (web-wasm/pkg/ is generated, not committed).
const glue = import.meta.glob<EnginePackage>("../../web-wasm/pkg/*.js");

function pickGlue(): (() => Promise<EnginePackage>) | null {
  const keys = Object.keys(glue).filter((k) => !k.endsWith("_bg.js"));
  const key = keys.find((k) => /trapscript/i.test(k)) ?? keys[0];
  return key ? glue[key] : null;
}

const failed = (stderr: string): RunResult => ({
  stdout: "",
  stderr,
  exit: EXIT.unavailable,
  gasUsed: null,
  gasTank: null,
  receipt: null,
});

let engine: Promise<EnginePackage | string> | null = null;

/** Loads the package once. Resolves to the package, or to the reason it failed. */
function load(): Promise<EnginePackage | string> {
  engine ??= (async () => {
    const importGlue = pickGlue();
    if (!importGlue) {
      return "The interpreter isn't built yet: build it with npm run wasm, then reload the page.";
    }
    try {
      const pkg = await importGlue();
      await pkg.default();
      return pkg;
    } catch (e) {
      return `The interpreter couldn't be loaded: ${e instanceof Error ? e.message : String(e)}`;
    }
  })();
  return engine;
}

function reply(message: WorkerReply): void {
  scope.postMessage(message);
}

async function handle(id: number, request: RunRequest): Promise<void> {
  const pkg = await load();
  if (typeof pkg === "string") return reply({ id, result: failed(pkg) });
  try {
    const r = pkg.run(request.source, request.input, request.mode);
    // copy into a plain object: wasm-bindgen may hand back a class instance
    const result: RunResult = {
      stdout: r.stdout,
      stderr: r.stderr,
      exit: r.exit,
      gasUsed: r.gasUsed ?? null,
      gasTank: r.gasTank ?? null,
      receipt: r.receipt ?? null,
    };
    reply({ id, result });
  } catch (e) {
    // a panic inside the wasm: report it, and let the client replace this worker
    const why = e instanceof Error ? e.message : String(e);
    reply({
      id,
      fatal: true,
      result: { ...failed(`The interpreter crashed: ${why}`), exit: EXIT.runtime },
    });
  }
}

// Runs one at a time, in order, so a queued run never overlaps a running one.
let queue = Promise.resolve();
scope.addEventListener("message", (e) => {
  const { id, request } = e.data;
  queue = queue.then(() => handle(id, request));
});

// Start loading straight away: the worker only exists once someone pressed Run.
void load();
