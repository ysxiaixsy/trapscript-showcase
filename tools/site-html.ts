// Build-time HTML expansion, so every page ships its real content as static HTML
// and reads the same with JavaScript off.
//
// 1. Chrome. <!-- top:PAGE --> and <!-- foot --> become the shared top bar and footer.
//
// 2. Lettering. An element written as
//      <h2 data-lettering="gas" class="ty-lesson">Gas</h2>
//    becomes the outlined SVG lettering from public/type/, drawn with a CSS mask at
//    the aspect ratio recorded in public/type/manifest.json. The text stays in the
//    element for screen readers, and is what shows if masks aren't supported.
//    Add data-font="diploma" for the second face.
//
// 3. Tour lessons. <!-- lesson:ID --> becomes the snippet src/samples/ID.trap,
//    highlighted, beside the output recorded from the native interpreter in
//    src/samples/recorded.json (see tools/record-outputs.mjs).
//
//    <code data-trap>SOURCE</code> highlights TrapScript written straight into a page,
//    the same way. Write the source HTML-escaped, as any text in a page.
//
// 4. Links. Pages write links from the site root (<a href="/tour.html">), and they
//    gain Vite's base, so the site also works from a sub-path like GitHub Pages.
//    Vite rebases img, link, script and inline style url()s to public files itself,
//    but leaves <a href> alone.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Plugin } from "vite";
import { highlight } from "../src/lang/words.ts";
import { exitMeaning } from "../src/engine/types.ts";

const ROOT = join(import.meta.dirname, "..");

type Size = { w: number; h: number };
type Manifest = Record<string, { text: string; pricedown: Size; diploma: Size }>;
type Recorded = Record<string, { stdout: string; stderr: string; exit: number }>;

export const esc = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const readJson = <T>(...path: string[]): T => JSON.parse(readFileSync(join(ROOT, ...path), "utf8")) as T;

function lettering(html: string, manifest: Manifest): string {
  const re = /<(h1|h2|h3|p|span)(\s[^>]*?)?\sdata-lettering="([\w-]+)"([^>]*)>([^<]*)<\/\1>/g;
  return html.replace(re, (_all, tag: string, before = "", slug: string, after: string, text: string) => {
    let attrs = `${before}${after}`;
    const font = /\sdata-font="(\w+)"/.exec(attrs)?.[1] ?? "pricedown";
    attrs = attrs.replace(/\sdata-font="\w+"/, "");
    const size = manifest[slug]?.[font as "pricedown" | "diploma"];
    if (!size) throw new Error(`No lettering for "${slug}" in ${font}: add it to tools/outline-type.mjs and run npm run type`);
    const ratio = Math.round((size.w / size.h) * 1000) / 1000;
    const style = `--ar:${ratio};--ty-url:url(/type/${slug}.${font}.svg)`;
    attrs = /\sclass="/.test(attrs) ? attrs.replace(/\sclass="/, ' class="ty ') : `${attrs} class="ty"`;
    return `<${tag}${attrs} style="${style}"><span class="ty-text">${text}</span><span class="ty-art" aria-hidden="true"></span></${tag}>`;
  });
}

export function highlighted(source: string): string {
  return highlight(source)
    .map(({ kind, text }) => (kind === "plain" ? esc(text) : `<span class="tk-${kind}">${esc(text)}</span>`))
    .join("");
}

/** The output block, shared shape with what tour.ts renders after a live run. */
function output(run: Recorded[string]): string {
  const hasReceipt = run.stderr.includes("\n  receipt:\n");
  const stdout = run.stdout ? `<pre class="stdout">${esc(run.stdout)}</pre>` : "";
  const stderr = !run.stderr
    ? ""
    : hasReceipt
      ? `<figure class="receipt"><figcaption>Receipt</figcaption><pre>${esc(run.stderr)}</pre></figure>`
      : `<pre class="stderr">${esc(run.stderr)}</pre>`;
  return `${stdout}${stderr}<p class="result-exit" data-exit="${run.exit}">exit ${run.exit}, ${exitMeaning(run.exit)}. Recorded from the native interpreter.</p>`;
}

function lessons(html: string, recorded: Recorded): string {
  return html.replace(/<!--\s*lesson:([\w-]+)\s*-->/g, (_all, id: string) => {
    const source = readFileSync(join(ROOT, "src", "samples", `${id}.trap`), "utf8");
    const run = recorded[id];
    if (!run) throw new Error(`No recorded output for "${id}": run npm run record`);
    return `<div class="lesson-cols">
      <pre class="snippet"><code data-sample="${id}">${highlighted(source.replace(/\n$/, ""))}</code></pre>
      <div class="lesson-out">
        <div class="result" id="result-${id}" aria-live="polite">${output(run)}</div>
        <button type="button" class="run-btn" data-run="${id}" aria-controls="result-${id}" hidden><span data-lettering="run-it">Run it</span></button>
      </div>
    </div>`;
  });
}

const unesc = (s: string) =>
  s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&amp;/g, "&");

function inlineSnippets(html: string): string {
  return html.replace(/<code data-trap>([\s\S]*?)<\/code>/g, (_all, source: string) => `<code>${highlighted(unesc(source))}</code>`);
}

const REPO = "https://github.com/ysxiaixsy/cmsc-124-rust";

/** Root-relative <a href="/...">, rebased onto Vite's base ("/" leaves them as they are). */
function rebaseLinks(html: string, base: string): string {
  return html.replace(/(<a\s[^>]*?\bhref=")\/(?!\/)/g, `$1${base}`);
}

/** <!-- top:PAGE --> and <!-- foot -->: the bar and footer every page shares. */
function chrome(html: string): string {
  const pages: [string, string, string][] = [
    ["index", "/", "Home"],
    ["play", "/play.html", "Playground"],
    ["tour", "/tour.html", "Tour"],
    ["install", "/install.html", "Install"],
  ];
  return html
    .replace(/<!--\s*top:(\w+)\s*-->/, (_all, page: string) => {
      const links = pages
        .map(([p, href, label]) => `<a href="${href}"${p === page ? ' aria-current="page"' : ""}>${label}</a>`)
        .join("");
      return `<a class="skip" href="#main">Skip to content</a>
  <header class="top">
    <a class="top-logo" href="/" aria-label="TrapScript home"><img src="/images/trapscript-logo.svg" alt="" width="138" height="133"></a>
    <nav aria-label="Site">${links}<a href="${REPO}">GitHub</a></nav>
  </header>`;
    })
    .replace(
      /<!--\s*foot\s*-->/,
      `<footer class="foot">
    <img class="foot-mark" src="/images/trapscript-wordmark.svg" alt="TrapScript" width="469" height="181" loading="lazy">
    <p class="foot-credits">Eusef Karl Blancada &amp; Joseph Patrick Salomeo</p>
    <p>CMSC 124, UP Visayas</p>
    <ul class="foot-links">
      <li><a href="${REPO}">Source on GitHub</a></li>
      <li><a href="${REPO}#known-limitations">Known limitations</a></li>
      <li><a href="/play.html">Playground</a></li>
      <li><a href="/tour.html">Tour</a></li>
      <li><a href="/install.html">Install</a></li>
    </ul>
  </footer>`,
    );
}

export function siteHtml(): Plugin {
  let base = "/";
  return {
    name: "trapscript-site-html",
    configResolved(config) {
      base = config.base;
    },
    transformIndexHtml: {
      order: "pre",
      handler(html) {
        const manifest = readJson<Manifest>("public", "type", "manifest.json");
        const recorded = readJson<Recorded>("src", "samples", "recorded.json");
        // lessons first: they bring their own lettering
        return rebaseLinks(lettering(inlineSnippets(lessons(chrome(html), recorded)), manifest), base);
      },
    },
  };
}
