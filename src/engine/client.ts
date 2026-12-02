// Main-thread side of the interpreter. The worker (and with it the wasm) is
// created on the first run, never on page load. stop() kills a runaway program
// by terminating the worker and starting a fresh one.

import type { RunRequest, RunResult, WorkerReply, WorkerRequest } from "./types";

/** Rejection reason for runs cut short by stop(). */
export class RunStopped extends Error {
  constructor() {
    super("Stopped before it finished.");
    this.name = "RunStopped";
  }
}

type Pending = { resolve: (r: RunResult) => void; reject: (e: Error) => void };

let worker: Worker | null = null;
let nextId = 1;
const pending = new Map<number, Pending>();

function spawn(): Worker {
  const w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: "trapscript" });
  w.addEventListener("message", (e: MessageEvent<WorkerReply>) => {
    const { id, result, fatal } = e.data;
    pending.get(id)?.resolve(result);
    pending.delete(id);
    if (fatal) restart(new Error("The interpreter crashed."));
  });
  w.addEventListener("error", (e) => {
    e.preventDefault();
    restart(new Error(e.message || "The interpreter's worker failed to start."));
  });
  return w;
}

/** Ends every run in flight with `reason` and starts over with a new worker. */
function restart(reason: Error): void {
  worker?.terminate();
  worker = null;
  for (const p of pending.values()) p.reject(reason);
  pending.clear();
  worker = spawn();
}

/** Runs one program. Runs queue up and finish in the order they were asked for. */
export function run(request: RunRequest): Promise<RunResult> {
  worker ??= spawn();
  const id = nextId++;
  const message: WorkerRequest = { id, request };
  return new Promise<RunResult>((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker!.postMessage(message);
  });
}

/** True while a run is in flight. */
export function busy(): boolean {
  return pending.size > 0;
}

/** Stops whatever is running (rejecting it with RunStopped) and readies a fresh worker. */
export function stop(): void {
  if (!worker) return;
  restart(new RunStopped());
}
