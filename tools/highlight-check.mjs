// Runs both TrapScript highlighters, the playground editor's (src/play/editor.ts)
// and the build-time one for static snippets (src/lang/words.ts), over tricky
// snippets and checks they colour the same words the VS Code grammar does.
// npm run check:highlight

import { EditorState } from "@codemirror/state";
import { ensureSyntaxTree } from "@codemirror/language";
import { highlightTree } from "@lezer/highlight";
import { highlight } from "../src/lang/words.ts";
import { trapscript, colours } from "../src/play/editor.ts";

// each case: the source, then every coloured run in order as "kind text"
const cases = [
  ['deal { spill("x"); } we out { spill("y"); }', ["keyword deal", "native spill", 'string "x"', "keyword we", "keyword out", "native spill", 'string "y"']],
  ["deal{ }we out{ }", ["keyword deal", "keyword we", "keyword out"]],
  ["deal { } we   out   { }", ["keyword deal", "keyword we", "keyword out"]],
  ["hold we = 1; hold out = we;", ["keyword hold", "number 1", "keyword hold"]],
  ["spittin we out;", ["keyword spittin"]],
  ["hold x = we out + 1;", ["keyword hold", "number 1"]],
  ["deal { } we out\n{ }", ["keyword deal"]],
  ["xwe out { } we outer { } we\tout_ { }", []],
  ["hold café = 1; spittin café;", ["keyword hold", "number 1", "keyword spittin"]],
  ["hold x² = 2; hold x2nd = x²;", ["keyword hold", "number 2", "keyword hold"]],
  ["hold holder = spillage + nahh + _hold + holdʼ;", ["keyword hold"]],
  ['spittin "a // not a comment";', ["keyword spittin", 'string "a // not a comment"']],
  ["hold x = 1; // hold nocap 2", ["keyword hold", "number 1", "comment // hold nocap 2"]],
  ["hold n = 1.5 + 2. + 10;", ["keyword hold", "number 1.5", "number 2.", "number 10"]],
  ["hold n = 12abc + 3;", ["keyword hold", "number 3"]],
  ["hold size = 1; spill (size); gas_left();", ["keyword hold", "number 1", "native spill", "native gas_left"]],
  ["nocap cap nil true false nocapper", ["literal nocap", "literal cap", "literal nil", "literal true", "literal false"]],
  ['spittin "two\nlines";', ["keyword spittin", 'string "two\nlines"']],
  ["motion add(a, b) { typeshi a + b; }", ["keyword motion", "keyword typeshi"]],
  ["ong (x) { pause; } wait (y) { } nah { spin (z) { } }", ["keyword ong", "keyword pause", "keyword wait", "keyword nah", "keyword spin"]],
  ["locked k = !nocap && cap;", ["keyword locked", "literal nocap", "literal cap"]],
];

// a class per character; a line break takes its neighbours' class when they agree
function smooth(text, classes) {
  for (let i = 0; i < text.length; i++) {
    if (text[i] === "\n") classes[i] = classes[i - 1] === classes[i + 1] ? classes[i - 1] : null;
  }
  return classes;
}

function runs(text, classes) {
  const out = [];
  let i = 0;
  while (i < text.length) {
    let j = i + 1;
    while (j < text.length && classes[j] === classes[i]) j++;
    if (classes[i]) out.push(`${classes[i].replace(/^tk-/, "")} ${text.slice(i, j)}`);
    i = j;
  }
  return out;
}

function staticClasses(source) {
  const classes = [];
  for (const { kind, text } of highlight(source)) {
    for (let i = 0; i < text.length; i++) classes.push(kind === "plain" ? null : `tk-${kind}`);
  }
  return smooth(source, classes);
}

function editorClasses(source) {
  const state = EditorState.create({ doc: source, extensions: [trapscript] });
  const tree = ensureSyntaxTree(state, state.doc.length, 5000);
  if (!tree) throw new Error("the editor's parse did not finish");
  const classes = new Array(source.length).fill(null);
  highlightTree(tree, colours, (from, to, cls) => classes.fill(cls, from, to));
  return smooth(source, classes);
}

let failed = 0;
const show = (list) => JSON.stringify(list);
for (const [source, expected] of cases) {
  for (const [name, classes] of [
    ["static", staticClasses(source)],
    ["editor", editorClasses(source)],
  ]) {
    const got = runs(source, classes);
    if (show(got) !== show(expected)) {
      failed++;
      console.log(`FAIL ${name}: ${show(source)}\n  expected ${show(expected)}\n  got      ${show(got)}`);
    }
  }
}
console.log(failed ? `${failed} failed` : `ok: ${cases.length} snippets, both highlighters`);
process.exit(failed ? 1 : 0);
