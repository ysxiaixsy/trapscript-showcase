// TrapScript's vocabulary, shared by the editor's highlighter and the build-time
// highlighter that colours the tour's static snippets.

export const KEYWORDS = [
  "hold",
  "locked",
  "ong",
  "wait",
  "nah",
  "spin",
  "pause",
  "motion",
  "typeshi",
  "spittin",
  "deal",
] as const;

export const LITERALS = ["nocap", "cap", "nil"] as const;

/** Bound before any program runs; not reserved, so a program can shadow them. */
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
  "gas",
  "gas_left",
  "receipts",
] as const;

export type TokenKind = "keyword" | "literal" | "native" | "string" | "number" | "comment" | "plain";

const keywords = new Set<string>(KEYWORDS);
const literals = new Set<string>(LITERALS);
const natives = new Set<string>(NATIVES);

export function wordKind(word: string): TokenKind {
  if (keywords.has(word)) return "keyword";
  if (literals.has(word)) return "literal";
  if (natives.has(word)) return "native";
  return "plain";
}

/**
 * Splits source into coloured runs. Strings may span lines and have no escapes,
 * as in the scanner; numbers are digits with an optional fractional part.
 */
export function highlight(source: string): { kind: TokenKind; text: string }[] {
  const out: { kind: TokenKind; text: string }[] = [];
  const re = /(\/\/[^\n]*)|("[^"]*"?)|(\d+(?:\.\d*)?)|([\p{L}_][\p{L}\p{N}_]*)|([^"\/\d\p{L}_]+|\/)/gu;
  for (const m of source.matchAll(re)) {
    const [text, comment, string, number, word] = m;
    const kind: TokenKind = comment
      ? "comment"
      : string
        ? "string"
        : number
          ? "number"
          : word
            ? wordKind(word)
            : "plain";
    const last = out[out.length - 1];
    if (last && last.kind === kind && kind === "plain") last.text += text;
    else out.push({ kind, text });
  }
  return out;
}
