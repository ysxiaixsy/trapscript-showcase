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
  /** what the CLI exits with: 0, 65 or 70, the only codes TrapScript has */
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

/** Exit codes follow the CLI (BSD sysexits). */
export const EXIT = {
  ran: 0,
  rejected: 65,
  runtime: 70,
} as const;

export function exitMeaning(exit: number): string {
  switch (exit) {
    case EXIT.ran:
      return "ran";
    case EXIT.rejected:
      return "rejected before running";
    case EXIT.runtime:
      return "runtime error";
    default:
      return "unknown";
  }
}

/**
 * Why the site, not TrapScript, ended a run. None of these is the program's
 * doing, so none has an exit code or any output:
 * - unavailable: the interpreter isn't built, or couldn't be loaded
 * - stack: the browser's own stack ran out before TrapScript's limits did
 * - crashed: the interpreter failed in some other way
 */
export type SiteFailureKind = "unavailable" | "stack" | "crashed";

export interface SiteFailure {
  kind: SiteFailureKind;
  /** a plain sentence for the page */
  message: string;
}

/** What client.run rejects with when the site couldn't run the program. */
export class SiteError extends Error {
  readonly kind: SiteFailureKind;

  constructor({ kind, message }: SiteFailure) {
    super(message);
    this.name = "SiteError";
    this.kind = kind;
  }
}

/** Worker protocol. */
export interface WorkerRequest {
  id: number;
  request: RunRequest;
}

/** Either the interpreter's result, or why the site couldn't get one. */
export type WorkerReply =
  | { id: number; result: RunResult; failure?: undefined; fatal?: undefined }
  | {
      id: number;
      result?: undefined;
      failure: SiteFailure;
      /** the wasm instance can't be trusted after this run; start a fresh worker */
      fatal?: boolean;
    };
