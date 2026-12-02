// The CodeMirror editor, loaded with a dynamic import so it never holds up the
// page: until it arrives, a plain textarea does the job (see pages/play.ts).

import { EditorState } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { HighlightStyle, StreamLanguage, bracketMatching, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import { wordKind } from "../lang/words";
import type { ProgramEditor } from "./program-editor";

interface ScanState {
  /** inside a string that started on an earlier line */
  inString: boolean;
}

const trapscript = StreamLanguage.define<ScanState>({
  name: "trapscript",
  startState: () => ({ inString: false }),
  token(stream, state) {
    if (state.inString) {
      if (stream.skipTo('"')) {
        stream.next();
        state.inString = false;
      } else {
        stream.skipToEnd();
      }
      return "string";
    }
    if (stream.eatSpace()) return null;
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.eat('"')) {
      if (stream.skipTo('"')) stream.next();
      else {
        stream.skipToEnd();
        state.inString = true;
      }
      return "string";
    }
    if (stream.match(/^\d+(\.\d*)?/)) return "number";
    if (stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u)) {
      const kind = wordKind(stream.current());
      return kind === "keyword" ? "keyword" : kind === "literal" ? "atom" : kind === "native" ? "builtin" : null;
    }
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: "//" } },
});

// the same classes the tour's static snippets use
const colours = HighlightStyle.define([
  { tag: tags.keyword, class: "tk-keyword" },
  { tag: tags.atom, class: "tk-literal" },
  { tag: tags.standard(tags.variableName), class: "tk-native" },
  { tag: tags.string, class: "tk-string" },
  { tag: tags.number, class: "tk-number" },
  { tag: tags.comment, class: "tk-comment" },
]);

const look = EditorView.theme(
  {
    "&": { height: "100%", color: "var(--slab-ink)", backgroundColor: "transparent", fontSize: "13.5px" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.55" },
    ".cm-content": { padding: "0.75rem 0", caretColor: "var(--key)" },
    ".cm-cursor": { borderLeftColor: "var(--key)", borderLeftWidth: "2px" },
    ".cm-gutters": { backgroundColor: "transparent", color: "#6f827c", border: "none" },
    ".cm-activeLine": { backgroundColor: "rgb(255 255 255 / 0.04)" },
    ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--slab-ink)" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": { backgroundColor: "rgb(231 181 74 / 0.28)" },
    ".cm-matchingBracket": { backgroundColor: "rgb(231 181 74 / 0.25)", outline: "1px solid rgb(231 181 74 / 0.6)" },
  },
  { dark: true },
);

export function createEditor(
  host: HTMLElement,
  doc: string,
  opts: { label: string; onRun: () => void; onChange: () => void },
): ProgramEditor {
  const view = new EditorView({
    parent: host,
    state: EditorState.create({
      doc,
      extensions: [
        lineNumbers(),
        highlightActiveLineGutter(),
        history(),
        drawSelection(),
        highlightActiveLine(),
        bracketMatching(),
        trapscript,
        syntaxHighlighting(colours),
        look,
        EditorState.tabSize.of(2),
        keymap.of([
          { key: "Mod-Enter", run: () => (opts.onRun(), true) },
          ...defaultKeymap,
          ...historyKeymap,
          indentWithTab,
        ]),
        EditorView.contentAttributes.of({ "aria-label": opts.label }),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) opts.onChange();
        }),
      ],
    }),
  });

  return {
    get: () => view.state.doc.toString(),
    set: (text) => {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, selection: { anchor: 0 } });
      view.scrollDOM.scrollTop = 0;
    },
    focus: () => view.focus(),
    destroy: () => view.destroy(),
  };
}
