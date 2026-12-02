// What the playground needs from an editor. A plain textarea provides it from
// first paint; CodeMirror (editor.ts) takes over once it has loaded.

export interface ProgramEditor {
  get(): string;
  set(text: string): void;
  focus(): void;
  destroy(): void;
}

export function textareaEditor(
  textarea: HTMLTextAreaElement,
  opts: { onRun: () => void; onChange: () => void },
): ProgramEditor {
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      opts.onRun();
    }
  };
  const onInput = () => opts.onChange();
  textarea.addEventListener("keydown", onKey);
  textarea.addEventListener("input", onInput);
  return {
    get: () => textarea.value,
    set: (text) => {
      textarea.value = text;
      textarea.scrollTop = 0;
    },
    focus: () => textarea.focus(),
    destroy: () => {
      textarea.removeEventListener("keydown", onKey);
      textarea.removeEventListener("input", onInput);
      textarea.remove();
    },
  };
}
