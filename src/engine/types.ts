// The contract between the site and the TrapScript interpreter compiled to wasm.
//
// The package lives at web-wasm/pkg/ (built by `npm run wasm`, not committed) and
// is produced by wasm-pack --target web: a default export that loads the wasm, and
// a `run` function that does what the CLI does for one program.

/** run = `./run <file>`, tokens = `--tokenize`, tree = `--parse`, eval = `--eval` */
export type Mode = "run" | "tokens" | "tree" | "eval";

export interface RunRequest {
  source: string;
  /** what `spill` reads, one line per call */
  input: string;
  mode: Mode;
}

export interface RunResult {
  stdout: string;
  /** exactly what the CLI prints to stderr, receipt included */
  stderr: string;
  exit: number;
  /** steps the program used, or null when the run didn't count them */
  gasUsed: number | null;
  /** the tank the program ran on, or null with no limit */
  gasTank: number | null;
  /** the receipt text, when receipts(...) was on and the error has one */
  receipt: string | null;
}

/** The module wasm-pack writes for --target web. */
export interface EnginePackage {
  default: (init?: unknown) => Promise<unknown>;
  run(source: string, input: string, mode: Mode): RunResult;
}

/**
 * Exit codes follow the CLI (BSD sysexits). 69 never comes from the interpreter:
 * the site uses it when the interpreter couldn't be loaded at all.
 */
export const EXIT = {
  ran: 0,
  rejected: 65,
  unavailable: 69,
  runtime: 70,
} as const;

export function exitMeaning(exit: number): string {
  switch (exit) {
    case EXIT.ran:
      return "ran";
    case EXIT.rejected:
      return "rejected before running";
    case EXIT.unavailable:
      return "interpreter not loaded";
    case EXIT.runtime:
      return "runtime error";
    default:
      return "stopped";
  }
}

/** Worker protocol. */
export interface WorkerRequest {
  id: number;
  request: RunRequest;
}

export interface WorkerReply {
  id: number;
  result: RunResult;
  /** the wasm instance can't be trusted after this run; start a fresh worker */
  fatal?: boolean;
}
