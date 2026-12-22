// The signed-in session. The token lives in this browser's storage until sign-out or expiry; the
// server keeps only its hash and can end it any time.

import { userResponseSchema } from "@rsauth/contracts";
import { useSyncExternalStore } from "react";
import { z } from "zod";

const KEY = "networthdb.session";

const sessionSchema = z.object({ token: z.string().min(1), user: userResponseSchema });
export type Session = z.output<typeof sessionSchema>;

function read(): Session | null {
  try {
    const parsed = sessionSchema.safeParse(JSON.parse(localStorage.getItem(KEY) ?? "null"));
    return parsed.success ? parsed.data : null;
  } catch {
    return null;
  }
}

let current = read();
const listeners = new Set<() => void>();

function announce(): void {
  for (const listener of listeners) listener();
}

export function getSession(): Session | null {
  return current;
}

export function setSession(session: Session | null): void {
  current = session;
  if (session) localStorage.setItem(KEY, JSON.stringify(session));
  else localStorage.removeItem(KEY);
  announce();
}

function subscribe(listener: () => void): () => void {
  // Signing in or out in another tab.
  const stored = (event: StorageEvent) => {
    if (event.key !== KEY && event.key !== null) return;
    current = read();
    listener();
  };
  listeners.add(listener);
  window.addEventListener("storage", stored);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", stored);
  };
}

export function useSession(): Session | null {
  return useSyncExternalStore(subscribe, getSession);
}
