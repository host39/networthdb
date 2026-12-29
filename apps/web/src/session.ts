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
let generation = 0;
const listeners = new Set<() => void>();

function replace(session: Session | null): void {
  if (current?.token !== session?.token || current?.user.id !== session?.user.id) {
    generation += 1;
  }
  current = session;
  for (const listener of listeners) listener();
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key === KEY || event.key === null) replace(read());
  });
}

export function getSession(): Session | null {
  return current;
}

export function getSessionGeneration(): number {
  return generation;
}

export function setSession(session: Session | null): void {
  if (session) localStorage.setItem(KEY, JSON.stringify(session));
  else localStorage.removeItem(KEY);
  replace(session);
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useSession(): Session | null {
  return useSyncExternalStore(subscribe, getSession);
}

export function useSessionGeneration(): number {
  return useSyncExternalStore(subscribe, getSessionGeneration);
}
