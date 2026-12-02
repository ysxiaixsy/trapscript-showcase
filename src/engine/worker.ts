// Runs TrapScript programs off the main thread. A run is synchronous inside the
// wasm, so the only way to stop a runaway program early is to terminate this
// worker; client.ts does that and starts a new one.

import type { EnginePackage, RunRequest, RunResult, SiteFailure, WorkerReply, WorkerRequest } from "./types";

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

let engine: Promise<EnginePackage | SiteFailure> | null = null;

/** Loads the package once. Resolves to the package, or to why it couldn't. */
function load(): Promise<EnginePackage | SiteFailure> {
  engine ??= (async () => {
    const importGlue = pickGlue();
    if (!importGlue) {
      return {
        kind: "unavailable",
        message: "The interpreter isn't built yet: build it with npm run wasm, then reload the page.",
      };
    }
    try {
      const pkg = await importGlue();
      await pkg.default();
      return pkg;
    } catch (e) {
      const why = e instanceof Error ? e.message : String(e);
      return { kind: "unavailable", message: `The interpreter couldn't be loaded: ${why}` };
    }
  })();
  return engine;
}

function reply(message: WorkerReply): void {
  scope.postMessage(message);
}

async function handle(id: number, request: RunRequest): Promise<void> {
  const pkg = await load();
  if ("kind" in pkg) return reply({ id, failure: pkg });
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
    // the engine's own stack ran out (a RangeError), or the wasm trapped. either way the run's
    // output is lost and this instance can't be trusted: the client replaces this worker
    const stack = e instanceof RangeError;
    const why = e instanceof Error ? e.message : String(e);
    reply({
      id,
      fatal: true,
      failure: stack
        ? { kind: "stack", message: "The browser ran out of stack before TrapScript's own limit; the run was stopped." }
        : { kind: "crashed", message: `The interpreter crashed (${why}); the run was stopped.` },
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
