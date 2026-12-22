import { createContext, useContext, useEffect } from "react";

/** What the pages can open that belongs to the frame around them. */
export type Shell = {
  openSearch: () => void;
  openHelp: () => void;
  /** Signs out, after a question when changes would get lost. */
  leave: () => Promise<void>;
};

export const ShellContext = createContext<Shell>({
  openSearch: () => undefined,
  openHelp: () => undefined,
  leave: async () => undefined,
});

export const useShell = () => useContext(ShellContext);

/** Whether a key belongs to a field or an open dialog rather than to the page. */
function busy(event: KeyboardEvent): boolean {
  const target = event.target;
  if (document.querySelector("dialog[open]")) return true;
  if (!(target instanceof HTMLElement)) return false;
  const field = target.closest("input, textarea, select, [contenteditable]");
  return !!field && !(field instanceof HTMLInputElement && field.type === "checkbox");
}

/** Calls `action` when `key` is pressed on the page, outside fields and dialogs. */
export function useShortcut(key: string, action: (() => void) | undefined): void {
  useEffect(() => {
    if (!action) return;
    const press = (event: KeyboardEvent) => {
      if (event.key !== key || event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.defaultPrevented || busy(event)) return;
      event.preventDefault();
      action();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [key, action]);
}

/** Calls the action of the second key pressed right after `first`. */
export function useSequence(first: string, actions: Record<string, () => void>): void {
  useEffect(() => {
    let armed = 0;
    const press = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || busy(event)) return;
      const action = actions[event.key];
      if (armed > Date.now() && action) {
        event.preventDefault();
        action();
        armed = 0;
        return;
      }
      armed = event.key === first ? Date.now() + 1200 : 0;
    };
    // Before the single keys, so the second one is not taken for a shortcut of its own.
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [first, actions]);
}
