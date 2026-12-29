import path from "@web/routes/path";
import { useSyncExternalStore } from "react";

type Landing = {
  location: Pick<Location, "pathname" | "search" | "hash">;
  history: Pick<History, "state" | "replaceState">;
};

export function takeEnrollmentFragment({ location, history }: Landing): string {
  const { pathname, search, hash } = location;
  if (pathname.replace(/\/+$/, "").toLowerCase() !== path.enroll || !hash) return "";
  history.replaceState(history.state, "", pathname + search);
  try {
    return decodeURIComponent(hash.slice(1));
  } catch {
    return "";
  }
}

let enrollment = "";
const listeners = new Set<() => void>();

function setEnrollment(value: string) {
  if (enrollment === value) return;
  enrollment = value;
  for (const listener of listeners) listener();
}

export function forgetEnrollment() {
  setEnrollment("");
}

export function startEnrollmentLanding() {
  const capture = () => setEnrollment(takeEnrollmentFragment(window));
  capture();
  window.addEventListener("hashchange", capture);
  window.addEventListener("popstate", () => {
    // A fragment navigation can fire both events. Leave capture to hashchange in that case.
    if (!window.location.hash) forgetEnrollment();
  });
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) forgetEnrollment();
  });
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useEnrollment() {
  return useSyncExternalStore(subscribe, () => enrollment);
}
