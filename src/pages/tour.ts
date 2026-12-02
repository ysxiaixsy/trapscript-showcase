// Tour enhancements: each lesson's Run it button re-runs its snippet live, and
// the lesson index follows the scroll. The page reads fine without any of this.

import { exitMeaning, type RunResult } from "../engine/types";

const fmt = (n: number) => n.toLocaleString("en-US");

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** Same shape as the recorded block tools/site-html.ts writes into the page. */
function renderLive(box: HTMLElement, r: RunResult): void {
  const parts: HTMLElement[] = [];
  if (r.stdout) parts.push(el("pre", "stdout", r.stdout));
  if (r.stderr && r.receipt !== null) {
    const fig = el("figure", "receipt");
    fig.append(el("figcaption", "", "Receipt"), el("pre", "", r.stderr));
    parts.push(fig);
  } else if (r.stderr) {
    parts.push(el("pre", "stderr", r.stderr));
  }
  let line = `exit ${r.exit}, ${exitMeaning(r.exit)}`;
  if (r.gasUsed !== null) {
    line += r.gasTank !== null ? `, ${fmt(r.gasUsed)} of ${fmt(r.gasTank)} steps` : `, ${fmt(r.gasUsed)} steps`;
  }
  const exit = el("p", "result-exit", `${line}. Just ran in your browser.`);
  exit.dataset.exit = String(r.exit);
  parts.push(exit);
  box.replaceChildren(...parts);
  box.dataset.live = "";
}

/** Keeps the recorded output and says why the live run didn't happen, as a note from the site. */
function renderUnavailable(box: HTMLElement, message: string): void {
  box.querySelector(".result-note")?.remove();
  box.append(el("p", "result-note", message));
}

async function runLesson(button: HTMLButtonElement): Promise<void> {
  const id = button.dataset.run!;
  const code = document.querySelector<HTMLElement>(`code[data-sample="${id}"]`);
  const box = document.getElementById(`result-${id}`);
  if (!code || !box || button.getAttribute("aria-busy") === "true") return;

  button.setAttribute("aria-busy", "true");
  try {
    const engine = await import("../engine/client");
    const result = await engine.run({ source: code.textContent ?? "", input: "", mode: "run" });
    renderLive(box, result);
  } catch (e) {
    // the site couldn't run it (SiteError): keep the recorded output, with the reason under it
    renderUnavailable(box, e instanceof Error ? e.message : String(e));
  } finally {
    button.removeAttribute("aria-busy");
  }
}

function enableRunButtons(): void {
  document.querySelectorAll<HTMLButtonElement>("button[data-run]").forEach((button) => {
    button.hidden = false;
    button.addEventListener("click", () => void runLesson(button));
  });
}

/** Marks the lesson being read in the index. */
function followScroll(): void {
  const links = new Map<string, HTMLAnchorElement>();
  document.querySelectorAll<HTMLAnchorElement>(".lesson-index a").forEach((a) => links.set(a.hash.slice(1), a));
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        for (const [id, a] of links) {
          if (id === e.target.id) {
            a.setAttribute("aria-current", "true");
            // on a phone the index is one scrolling row: keep the current lesson in view
            const row = a.closest("ol")!;
            if (row.scrollWidth > row.clientWidth) {
              row.scrollLeft = a.offsetLeft - (row.clientWidth - a.offsetWidth) / 2;
            }
          } else {
            a.removeAttribute("aria-current");
          }
        }
      }
    },
    { rootMargin: "-35% 0px -60% 0px" },
  );
  document.querySelectorAll(".lesson").forEach((s) => io.observe(s));
}

enableRunButtons();
followScroll();
