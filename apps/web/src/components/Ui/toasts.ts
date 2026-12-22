import { useSyncExternalStore } from "react";

export type Toast = { id: number; text: string; tone: "plain" | "bad" };

const SHOWN_MS = 6000;

let toasts: Toast[] = [];
let next = 1;
const listeners = new Set<() => void>();

function set(changed: Toast[]): void {
  toasts = changed;
  for (const listener of listeners) listener();
}

export function dismiss(id: number): void {
  set(toasts.filter((shown) => shown.id !== id));
}

export function toast(text: string, tone: Toast["tone"] = "plain"): void {
  const id = next++;
  set([...toasts.filter((shown) => shown.text !== text), { id, text, tone }]);
  setTimeout(() => dismiss(id), SHOWN_MS);
}

export function useToasts(): Toast[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => toasts
  );
}
