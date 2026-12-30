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

export function takeRecoveryFragment({ location, history }: Landing): string {
  const { pathname, search, hash } = location;
  if (pathname.replace(/\/+$/, "").toLowerCase() !== path.recovery || !hash) return "";
  history.replaceState(history.state, "", pathname + search);
  const tokens = new URLSearchParams(hash.slice(1)).getAll("token");
  return tokens.length === 1 ? tokens[0] : "";
}

type LandingProof = { kind: "administrator" | "recovery"; token: string };

let proof: LandingProof | undefined;
const listeners = new Set<() => void>();

function setProof(value?: LandingProof) {
  if (proof?.kind === value?.kind && proof?.token === value?.token) return;
  proof = value;
  for (const listener of listeners) listener();
}

export function forgetEnrollment() {
  setProof();
}

export function startEnrollmentLanding() {
  const capture = () => {
    const enrollment = takeEnrollmentFragment(window);
    if (enrollment) {
      setProof({ kind: "administrator", token: enrollment });
      return;
    }
    const recovery = takeRecoveryFragment(window);
    setProof(recovery ? { kind: "recovery", token: recovery } : undefined);
  };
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
  return useSyncExternalStore(subscribe, () =>
    proof?.kind === "administrator" ? proof.token : ""
  );
}

export function useRecoveryToken() {
  return useSyncExternalStore(subscribe, () => (proof?.kind === "recovery" ? proof.token : ""));
}
