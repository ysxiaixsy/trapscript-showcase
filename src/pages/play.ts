// The playground: example chips, the program window and input slip, the Ring it
// up key, and the printed output. The interpreter only loads on the first run.

import { EXIT, type Mode, type RunResult } from "../engine/types";
import { h } from "../play/dom";
import { Printout, type View } from "../play/printout";
import { textareaEditor, type ProgramEditor } from "../play/program-editor";
import { SAMPLES, sampleById, type Sample } from "../play/samples";
import { decodeShare, encodeShare } from "../play/share";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const chipRow = $<HTMLDivElement>("chips");
const editorHost = $<HTMLDivElement>("editor");
const fileLabel = $<HTMLSpanElement>("file");
const input = $<HTMLTextAreaElement>("input");
const ringKey = $<HTMLButtonElement>("ring");
const stopKey = $<HTMLButtonElement>("stop");
const shareKey = $<HTMLButtonElement>("share");
const status = $<HTMLParagraphElement>("status");
const tray = $<HTMLDivElement>("tray");

/** The example on screen, or null for a shared or hand-written program. */
let sample: Sample | null = null;
let printout: Printout | null = null;
/** what the current printout was rung up from, so its other tabs describe the same program */
let printed = { source: "", input: "" };
let running = 0;

let editor: ProgramEditor = textareaEditor($<HTMLTextAreaElement>("program"), {
  onRun: () => void ringUp(),
  onChange: edited,
});

// ---------- the engine, loaded on first use ----------

let client: Promise<typeof import("../engine/client")> | null = null;
const engine = () => (client ??= import("../engine/client"));

async function run(source: string, stdin: string, mode: Mode): Promise<RunResult> {
  running++;
  busy();
  try {
    return await (await engine()).run({ source, input: stdin, mode });
  } finally {
    running--;
    busy();
  }
}

function busy(): void {
  const on = running > 0;
  ringKey.setAttribute("aria-disabled", String(on));
  ringKey.textContent = on ? "Printing…" : "Ring it up";
  stopKey.hidden = !on;
}

function stop(): void {
  void engine().then((c) => c.stop());
}

// ---------- the printer ----------

function trayMessage(text: string, cls = "tray-idle"): void {
  tray.replaceChildren(h("p", { class: cls }, text));
}

function feed(): void {
  tray.classList.remove("is-printing");
  void tray.offsetWidth; // restart the feed animation
  tray.classList.add("is-printing");
}

function describeFailure(e: unknown): string {
  if (e instanceof Error && e.name === "RunStopped") {
    return "Stopped before it finished, so nothing was printed. Left alone, a program that never ends runs out of gas after 20,000,000 steps.";
  }
  return e instanceof Error ? e.message : String(e);
}

async function ringUp(): Promise<void> {
  if (running) return;
  const source = editor.get();
  const stdin = input.value;
  const title = sample && source === sample.source ? sample.title : "Your program";
  trayMessage("Printing…");
  try {
    const result = await run(source, stdin, "run");
    if (result.exit === EXIT.unavailable) {
      printout = null;
      trayMessage(result.stderr.trim(), "tray-note");
      return;
    }
    printed = { source, input: stdin };
    printout = new Printout(title, result, (view) => void showView(view));
    tray.replaceChildren(printout.element);
    feed();
  } catch (e) {
    printout = null;
    trayMessage(describeFailure(e), "tray-note");
  }
}

async function showView(view: View): Promise<void> {
  const strip = printout;
  if (!strip) return;
  strip.select(view);
  if (strip.has(view)) return;
  try {
    strip.show(view, await run(printed.source, printed.input, view));
  } catch (e) {
    strip.fail(view, describeFailure(e));
  }
}

// ---------- examples, share links and the address bar ----------

const chips = SAMPLES.map((s) => {
  const chip = h("button", { type: "button", class: "chip", "data-id": s.id, "aria-pressed": "false" }, s.title);
  chip.addEventListener("click", () => loadSample(s, true));
  return chip;
});
chipRow.append(...chips);

function pressChip(id: string | null): void {
  chips.forEach((c) => c.setAttribute("aria-pressed", String(c.dataset.id === id)));
  // on a phone the chips are one scrolling row: bring the pressed one into it
  const pressed = chips.find((c) => c.dataset.id === id);
  if (pressed && chipRow.scrollWidth > chipRow.clientWidth) {
    chipRow.scrollLeft += pressed.getBoundingClientRect().left - chipRow.getBoundingClientRect().left - 12;
  }
}

function edited(): void {
  if (sample) fileLabel.textContent = editor.get() === sample.source ? sample.file : `${sample.file}, edited`;
  status.textContent = "";
}

function loadSample(s: Sample, fromChip = false): void {
  sample = s;
  editor.set(s.source);
  input.value = s.input;
  fileLabel.textContent = s.file;
  pressChip(s.id);
  status.textContent = "";
  printout = null;
  trayMessage("Printer ready. Press Ring it up to run the program and print what it says.");
  if (fromChip) history.replaceState(null, "", `${location.pathname}?sample=${encodeURIComponent(s.id)}`);
}

async function loadFromAddress(): Promise<void> {
  const shared = await decodeShare(location.hash);
  if (shared) {
    sample = null;
    editor.set(shared.source);
    input.value = shared.input;
    fileLabel.textContent = "shared.trap";
    pressChip(null);
    printout = null;
    trayMessage("A shared program. Press Ring it up to run it.");
    return;
  }
  const wanted = sampleById(new URLSearchParams(location.search).get("sample"));
  loadSample(wanted ?? SAMPLES[0]);
}

async function share(): Promise<void> {
  const hash = await encodeShare({ source: editor.get(), input: input.value });
  history.replaceState(null, "", location.pathname + hash);
  const link = location.href;
  try {
    await navigator.clipboard.writeText(link);
    status.textContent = "Link copied. It holds the program and its input.";
  } catch {
    status.textContent = "Couldn't reach the clipboard: copy the link from the address bar.";
  }
}

// ---------- wiring ----------

ringKey.addEventListener("click", () => void ringUp());
stopKey.addEventListener("click", stop);
shareKey.addEventListener("click", () => void share());
input.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    void ringUp();
  }
});
input.addEventListener("input", () => (status.textContent = ""));
window.addEventListener("hashchange", () => void loadFromAddress());

/** Swaps in CodeMirror once it has loaded; the textarea works until then. */
async function upgradeEditor(): Promise<void> {
  const { createEditor } = await import("../play/editor");
  const text = editor.get();
  const hadFocus = document.activeElement?.id === "program";
  editor.destroy();
  editorHost.classList.add("is-rich");
  editor = createEditor(editorHost, text, {
    label: "Program",
    onRun: () => void ringUp(),
    onChange: edited,
  });
  // the label pointed at the textarea; now it focuses the editor
  const label = document.querySelector<HTMLLabelElement>('label[for="program"]')!;
  label.removeAttribute("for");
  label.addEventListener("click", () => editor.focus());
  if (hadFocus) editor.focus();
}

void loadFromAddress().then(upgradeEditor);
