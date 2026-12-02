// The playground's output, printed like a till receipt: a thermal-paper strip
// with Run / Tokens / Tree tabs, an exit-code stamp and a fuel gauge for gas,
// plus a red void receipt when the program asked for receipts and got one.

import { exitMeaning, type RunResult } from "../engine/types";
import { h } from "./dom";

export type View = "run" | "tokens" | "tree";

const VIEWS: [View, string][] = [
  ["run", "Run"],
  ["tokens", "Tokens"],
  ["tree", "Tree"],
];

/** Runaway output stays printable: past this many lines the strip says how many more there were. */
const MAX_LINES = 2000;

const fmt = (n: number) => n.toLocaleString("en-US");

function splitLines(text: string): string[] {
  return text === "" ? [] : text.replace(/\n$/, "").split("\n");
}

function printed(text: string, cls: string): HTMLElement[] {
  const lines = splitLines(text);
  const shown = lines.slice(0, MAX_LINES).map((t) => h("div", { class: cls }, t === "" ? " " : t));
  if (lines.length > MAX_LINES) {
    shown.push(h("div", { class: "out-line out-none" }, `… ${fmt(lines.length - MAX_LINES)} more lines not shown`));
  }
  return shown;
}

/** --tokenize prints Rust's pretty debug format; one row per token reads better on a strip. */
function compactTokens(raw: string): string | null {
  const re = /token_type:\s*(\w+),\s*lexeme:\s*"((?:[^"\\]|\\.)*)",[\s\S]*?line:\s*(\d+),/g;
  const rows = [...raw.matchAll(re)].map((m) => `${("L" + m[3]).padEnd(5)}${m[1].padEnd(14)}${m[2]}`);
  return rows.length ? rows.join("\n") : null;
}

export function stamp(exit: number): HTMLElement {
  return h(
    "div",
    { class: "stamp", "data-exit": exit },
    h("span", { class: "stamp-code" }, `exit ${exit}`),
    h("span", { class: "stamp-means" }, exitMeaning(exit)),
  );
}

/** Half-moon fuel gauge; the needle shows what's left in the tank. Never invents a reading. */
export function gasGauge(r: RunResult): HTMLElement {
  const cx = 60;
  const cy = 58;
  const rad = 46;
  const at = (f: number, len: number) => {
    const t = Math.PI * (1 - f);
    return [cx + len * Math.cos(t), cy - len * Math.sin(t)].map((v) => v.toFixed(2));
  };
  const ticks = [0, 0.25, 0.5, 0.75, 1]
    .map((f) => {
      const [x1, y1] = at(f, rad - 7);
      const [x2, y2] = at(f, rad);
      return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`;
    })
    .join("");
  const [lx, ly] = at(0.15, rad);
  const { gasUsed: used, gasTank: tank } = r;
  let needle = "";
  if (used !== null && tank !== null && tank > 0) {
    const [nx, ny] = at(Math.max(0, 1 - used / tank), rad - 10);
    needle = `<line class="gauge-needle" x1="${cx}" y1="${cy}" x2="${nx}" y2="${ny}"/>`;
  }
  const dial = h("div", { class: "gauge-dial" });
  dial.innerHTML = `<svg viewBox="0 0 120 70" aria-hidden="true" focusable="false">
    <path class="gauge-arc" d="M ${cx - rad} ${cy} A ${rad} ${rad} 0 0 1 ${cx + rad} ${cy}"/>
    <path class="gauge-low" d="M ${cx - rad} ${cy} A ${rad} ${rad} 0 0 1 ${lx} ${ly}"/>
    <g class="gauge-ticks">${ticks}</g>
    <text x="${cx - rad + 4}" y="${cy + 10}" class="gauge-ef">E</text>
    <text x="${cx + rad - 4}" y="${cy + 10}" class="gauge-ef" text-anchor="end">F</text>
    ${needle}
    <circle cx="${cx}" cy="${cy}" r="4" class="gauge-hub"/>
  </svg>`;

  let reading: HTMLElement;
  if (used === null) {
    reading = h("p", { class: "gauge-read" }, h("strong", null, "—"), " this run didn't count its steps");
  } else if (tank === null) {
    reading = h("p", { class: "gauge-read" }, h("strong", null, fmt(used)), " steps used, no limit set");
  } else {
    const empty = used >= tank;
    reading = h(
      "p",
      { class: "gauge-read" },
      h("strong", null, fmt(used)),
      ` of ${fmt(tank)} steps used${empty ? ", tank empty" : ""}`,
    );
  }
  return h(
    "div",
    { class: "gauge", role: "group", "aria-label": "Gas", "data-empty": used === null || tank === null },
    dial,
    h("div", null, h("p", { class: "gauge-label" }, "Gas tank"), reading),
  );
}

function line(label: string, value: string): HTMLElement {
  return h(
    "div",
    { class: "leader" },
    h("span", { class: "leader-l" }, label),
    h("span", { class: "leader-dots", "aria-hidden": "true" }),
    h("span", { class: "leader-v" }, value),
  );
}

const rule = () => h("hr", { class: "rule" });

/** The run's stderr without the receipt, which gets its own slip. */
function errorText(r: RunResult): string {
  if (r.receipt && r.stderr.includes(r.receipt)) return r.stderr.replace(r.receipt, "").replace(/\n+$/, "\n");
  return r.stderr;
}

function panelBody(view: View, r: RunResult): HTMLElement[] {
  if (view === "run") {
    const out = [...printed(r.stdout, "out-line"), ...printed(errorText(r), "out-line out-err")];
    return out.length ? [h("div", { class: "printed" }, ...out)] : [h("p", { class: "out-none" }, "(nothing printed)")];
  }
  const body: HTMLElement[] = [];
  if (r.stdout) {
    const compact = view === "tokens" ? compactTokens(r.stdout) : null;
    body.push(h("pre", { class: `dump${view === "tree" ? " dump-wrap" : ""}` }, compact ?? r.stdout));
  }
  if (r.stderr) body.push(h("div", { class: "printed" }, ...printed(r.stderr, "out-line out-err")));
  return body.length ? body : [h("p", { class: "out-none" }, "(nothing printed)")];
}

let nextStrip = 0;

/** One printed strip. Tabs ask for their view through `onView`; the page runs it and calls `show`. */
export class Printout {
  readonly element: HTMLElement;
  private view: View = "run";
  private readonly results = new Map<View, RunResult>();
  private readonly tabs: HTMLButtonElement[];
  private readonly panel: HTMLElement;
  private readonly stampSlot: HTMLElement;

  constructor(title: string, run: RunResult, onView: (view: View) => void) {
    const id = `strip-${++nextStrip}`;
    this.results.set("run", run);
    this.tabs = VIEWS.map(([view, label]) =>
      h("button", { type: "button", role: "tab", id: `${id}-${view}`, "aria-controls": `${id}-panel`, "data-view": view }, label),
    );
    this.panel = h("div", { class: "panel", id: `${id}-panel`, role: "tabpanel", tabindex: 0 });
    this.stampSlot = h("div", { class: "stamp-slot" });

    const tablist = h("div", { class: "tabs", role: "tablist", "aria-label": "Output view" }, ...this.tabs);
    tablist.addEventListener("click", (e) => {
      const view = (e.target as HTMLElement).closest<HTMLElement>("[data-view]")?.dataset.view as View | undefined;
      if (view) onView(view);
    });
    tablist.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      const i = VIEWS.findIndex(([v]) => v === this.view) + (e.key === "ArrowRight" ? 1 : -1);
      const next = VIEWS[(i + VIEWS.length) % VIEWS.length][0];
      onView(next);
      this.tabs.find((t) => t.dataset.view === next)?.focus();
    });

    const strip = h(
      "article",
      { class: "strip strip-out", "aria-label": `Printout: ${title}` },
      h(
        "div",
        { class: "paper paper-bottom" },
        h("div", { class: "out-head" }, h("h2", { class: "out-title" }, title), this.stampSlot),
        tablist,
        rule(),
        this.panel,
        rule(),
        gasGauge(run),
        rule(),
        line("lines printed", fmt(splitLines(run.stdout).length)),
        line("exit", `${run.exit} (${exitMeaning(run.exit)})`),
      ),
    );

    const parts: HTMLElement[] = [strip];
    if (run.receipt) parts.push(voidReceipt(run));
    this.element = h("div", { class: "strips" }, ...parts);
    this.select("run");
  }

  has(view: View): boolean {
    return this.results.has(view);
  }

  /** Shows a view, or a "printing" line until its result arrives. */
  select(view: View): void {
    this.view = view;
    this.tabs.forEach((t) => {
      const on = t.dataset.view === view;
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on ? 0 : -1;
    });
    this.panel.setAttribute("aria-labelledby", this.tabs.find((t) => t.dataset.view === view)!.id);
    const r = this.results.get(view);
    if (r) {
      this.panel.replaceChildren(...panelBody(view, r));
      this.stampSlot.replaceChildren(stamp(r.exit));
    } else {
      this.panel.replaceChildren(h("p", { class: "out-none" }, "Printing…"));
      this.stampSlot.replaceChildren();
    }
  }

  show(view: View, r: RunResult): void {
    this.results.set(view, r);
    if (this.view === view) this.select(view);
  }

  /** A view's run was cut short (stopped, or the site couldn't run it): a note from the site, with no stamp. */
  fail(view: View, message: string): void {
    if (this.view !== view) return;
    this.panel.replaceChildren(h("p", { class: "out-site" }, message));
    this.stampSlot.replaceChildren();
  }
}

export function voidReceipt(r: RunResult): HTMLElement {
  const errorLine = splitLines(errorText(r)).at(-1) ?? "";
  return h(
    "aside",
    { class: "strip strip-void", "aria-label": "Error receipt" },
    h(
      "div",
      { class: "paper paper-both" },
      h(
        "div",
        { class: "void-head" },
        h("p", { class: "void-mark", "aria-hidden": "true" }, "VOID"),
        h("h2", { class: "void-title" }, "Error receipt"),
        h("p", { class: "void-sub" }, "receipts(...) is on: the failed operation, its values, and the calls that led there."),
      ),
      rule(),
      errorLine ? h("p", { class: "void-error" }, errorLine) : null,
      h("pre", { class: "void-body" }, r.receipt!.replace(/\n$/, "")),
    ),
  );
}
