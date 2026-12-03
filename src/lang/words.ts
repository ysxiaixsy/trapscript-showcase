// How the site colours TrapScript: the word lists and the scanner behind both the
// playground editor (src/play/editor.ts) and the build-time highlighter for the
// tour's static snippets (tools/site-html.ts).
//
// Mirrors the VS Code grammar, trapscript-tools/vscode/syntaxes/trapscript.tmLanguage.json
// at trapscript-tools commit cd127c4. Its scopes map onto the site's --tk-* colours:
//   keyword.control, storage.type, keyword.other.print, deal-fallback  -> keyword
//   constant.language                                                  -> literal
//   support.function.builtin (a native right before "(")               -> native
//   string.quoted.double, constant.numeric, comment.line               -> string, number, comment
// The site has no colour for function names, operators or punctuation, so those
// (entity.name.function*, keyword.operator.*, punctuation.*) stay plain.

/** keyword.control */
export const CONTROL = ["ong", "wait", "nah", "spin", "pause", "typeshi", "deal"] as const;

/** storage.type */
export const STORAGE = ["hold", "locked", "motion"] as const;

/** keyword.other.print */
export const PRINT = ["spittin"] as const;

export const KEYWORDS = [...CONTROL, ...STORAGE, ...PRINT] as const;

/**
 * Not keywords: `we out` is a deal's fallback (`deal { } we out { }`) only as the
 * two words right before a block. Anywhere else they are ordinary names.
 */
export const FALLBACK = ["we", "out"] as const;

/** constant.language */
export const CONSTANTS = ["nocap", "cap", "nil", "true", "false"] as const;

/** Bound before any program runs; not reserved, so coloured only when called. */
export const NATIVES = [
  "spill",
  "digits",
  "sayit",
  "size",
  "slice",
  "has",
  "stash",
  "stack",
  "grab",
  "put",
  "gas_left",
  "gas",
  "receipts",
] as const;

export type TokenKind = "keyword" | "literal" | "native" | "string" | "number" | "comment" | "plain";

const keywords = new Set<string>(KEYWORDS);
const constants = new Set<string>(CONSTANTS);
const natives = new Set<string>(NATIVES);

// Names follow the interpreter's scanner (interpreter/src/tokenizer.rs): a name
// starts with a char where Rust's char::is_alphabetic holds, or "_", and goes on
// through is_alphanumeric chars and "_". Those are Unicode Alphabetic and
// Alphabetic-or-Numeric, so `café` and `x²` are each one name. The grammar's
// \p{L} / \p{L}\p{N} is the same for every letter in practice.
const NAME = /[\p{Alphabetic}_][\p{Alphabetic}\p{N}_]*/uy;
const NAME_CHAR = /[\p{Alphabetic}\p{N}_]/u;
const GLUED = /[\p{Alphabetic}\p{N}_]*/uy;
const NUMBER = /[0-9]+(?:\.[0-9]*)?/y;
const SPACE = /\s+/y;

// TextMate matches line by line, so every look-around stays on the current line.
const WE_OUT_AHEAD = /^\s+out\s*\{/u; // after "we": (we)\s+(out)(?=\s*\{)
const WE_OUT_BEHIND = /(?:^|[^\p{Alphabetic}\p{N}_])we\s+$/u; // before "out"
const BLOCK_AHEAD = /^\s*\{/;
const CALL_AHEAD = /^\s*\(/;

function at(re: RegExp, line: string, pos: number): string | null {
  re.lastIndex = pos;
  return re.exec(line)?.[0] ?? null;
}

function nameKind(name: string, line: string, start: number, end: number): TokenKind {
  if (keywords.has(name)) return "keyword";
  if (constants.has(name)) return "literal";
  if (natives.has(name)) return CALL_AHEAD.test(line.slice(end)) ? "native" : "plain";
  if (name === "we") return WE_OUT_AHEAD.test(line.slice(end)) ? "keyword" : "plain";
  if (name === "out") {
    return WE_OUT_BEHIND.test(line.slice(0, start)) && BLOCK_AHEAD.test(line.slice(end)) ? "keyword" : "plain";
  }
  return "plain";
}

export interface Scanned {
  kind: TokenKind;
  /** where the token ends in the line */
  end: number;
  /** whether a string is still open at the end of the line */
  inString: boolean;
}

/**
 * Scans the one token of `line` that starts at `pos` (pos < line.length).
 * `inString` says a string opened on an earlier line is still open. Strings have
 * no escapes and may span lines, as in the interpreter.
 */
export function scanToken(line: string, pos: number, inString: boolean): Scanned {
  if (inString) {
    const close = line.indexOf('"', pos);
    return close < 0 ? { kind: "string", end: line.length, inString: true } : { kind: "string", end: close + 1, inString: false };
  }
  const space = at(SPACE, line, pos);
  if (space) return { kind: "plain", end: pos + space.length, inString: false };
  if (line.startsWith("//", pos)) return { kind: "comment", end: line.length, inString: false };
  if (line[pos] === '"') return scanToken(line, pos + 1, true);

  const number = at(NUMBER, line, pos);
  if (number) {
    const end = pos + number.length;
    // like the grammar's (?![\p{L}\p{N}_]): "12abc" colours none of it
    if (end < line.length && NAME_CHAR.test(String.fromCodePoint(line.codePointAt(end)!))) {
      return { kind: "plain", end: end + at(GLUED, line, end)!.length, inString: false };
    }
    return { kind: "number", end, inString: false };
  }

  const name = at(NAME, line, pos);
  if (name) {
    const end = pos + name.length;
    return { kind: nameKind(name, line, pos, end), end, inString: false };
  }

  // anything else is one plain character (a whole code point)
  return { kind: "plain", end: pos + String.fromCodePoint(line.codePointAt(pos)!).length, inString: false };
}

/** Splits a whole source into coloured runs, for the static snippets. */
export function highlight(source: string): { kind: TokenKind; text: string }[] {
  const out: { kind: TokenKind; text: string }[] = [];
  const push = (kind: TokenKind, text: string) => {
    const last = out[out.length - 1];
    if (last && last.kind === kind && (kind === "plain" || kind === "string")) last.text += text;
    else out.push({ kind, text });
  };
  let inString = false;
  source.split("\n").forEach((line, i) => {
    if (i > 0) push(inString ? "string" : "plain", "\n");
    let pos = 0;
    while (pos < line.length) {
      const t = scanToken(line, pos, inString);
      push(t.kind, line.slice(pos, t.end));
      pos = t.end;
      inString = t.inString;
    }
  });
  return out;
}
