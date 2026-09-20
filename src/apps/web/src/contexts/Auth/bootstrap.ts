import type { TokenPair } from "@web/utils/api/routes/auth/types";
import { ApiError } from "@web/utils/api/types";

/** Whether bootstrap should wipe the refresh token after a failed session restore. */
export function shouldClearSession(error: unknown): boolean {
  if (error instanceof ApiError && (error.status === 429 || error.status >= 500)) {
    return false;
  }
  return true;
}

type BootstrapCallbacks = {
  readRefreshToken: () => string | null;
  refreshSessionToken: () => Promise<TokenPair>;
  completeLogin: (tokens: TokenPair) => Promise<void>;
  clearSession: () => void;
  setAnonymous: () => void;
};

let bootstrapPromise: Promise<void> | null = null;

export function runAuthBootstrap(callbacks: BootstrapCallbacks): Promise<void> {
  if (!bootstrapPromise) {
    bootstrapPromise = (async () => {
      if (!callbacks.readRefreshToken()) {
        callbacks.setAnonymous();
        return;
      }

      try {
        await callbacks.completeLogin(await callbacks.refreshSessionToken());
      } catch (error) {
        if (!shouldClearSession(error)) {
          callbacks.setAnonymous();
          return;
        }
        callbacks.clearSession();
      }
    })().finally(() => {
      bootstrapPromise = null;
    });
  }
  return bootstrapPromise;
}
