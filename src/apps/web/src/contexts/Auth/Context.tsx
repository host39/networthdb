import { runAuthBootstrap } from "@web/contexts/Auth/bootstrap";
import {
  clearRefreshToken,
  type LoginNotice,
  readRefreshToken,
  writeLoginNotice,
} from "@web/contexts/Auth/storage";
import { setCachedAuthUser } from "@web/contexts/Auth/user";
import { path } from "@web/router/path";
import { invalidateAllAccountCaches } from "@web/utils/api/routes/accounts";
import {
  applyTokenPair,
  clearSessionTokenCache,
  endSession,
  fetchMe,
  getSessionToken,
  login as loginRequest,
  logout as logoutRequest,
  refreshSessionToken,
  watchSession,
} from "@web/utils/api/routes/auth";
import type {
  AuthUser,
  LoginResult,
  MeResponse,
  TokenPair,
} from "@web/utils/api/routes/auth/types";
import { fetchExportStatus } from "@web/utils/api/routes/backup";
import { invalidateCreditCardCatalogBulk } from "@web/utils/api/routes/credit-cards";
import { fetchJob } from "@web/utils/api/routes/jobs";
import type { JobApi } from "@web/utils/api/routes/jobs/types";
import { decryptDisplayName, meToAuthUser } from "@web/utils/crypto/profile";
import { clearDEK, restoreDEK, writeDEK } from "@web/utils/crypto/session";
import { setupVault, tryAutoUnlock, type UnlockContext } from "@web/utils/crypto/vault";
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

type VaultStatus = "none" | "unlocked" | "locked";

type AuthStatus = "loading" | "authenticated" | "anonymous";

type AuthContextValue = {
  status: AuthStatus;
  vaultStatus: VaultStatus;
  user: AuthUser | null;
  me: MeResponse | null;
  login: (username: string, password: string) => Promise<LoginResult>;
  /** Signs out and reloads into the sign-in page, where `notice` is shown once. */
  logout: (notice?: LoginNotice) => Promise<void>;
  updateDisplayName: (name: string | null) => void;
  applyMe: (me: MeResponse) => Promise<void>;
  completeLogin: (tokens: TokenPair, ctx?: UnlockContext) => Promise<void>;
  completeVaultSetup: (passphrase: string, recoveryPhrase: string) => Promise<void>;
  vaultSetupInProgress: boolean;
  completeVaultUnlock: (dek: CryptoKey, me?: MeResponse) => Promise<void>;
  /** Follow a backup restore to its end, then lock the vault: its keys were replaced. */
  watchRestore: (jobId: string, onDone?: (job: JobApi) => void) => void;
};

const RESTORE_POLL_MS = 3_000;

const AuthContext = createContext<AuthContextValue | null>(null);

function toVaultStatus(me: MeResponse, dek: CryptoKey | null): VaultStatus {
  if (!me.vaultInitialized) {
    return "none";
  }
  return dek ? "unlocked" : "locked";
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<AuthStatus>("loading");
  const [vaultStatus, setVaultStatus] = useState<VaultStatus>("none");
  const [vaultSetupInProgress, setVaultSetupInProgress] = useState(false);
  const [user, setUser] = useState<AuthUser | null>(null);
  const [me, setMe] = useState<MeResponse | null>(null);
  const meRef = useRef<MeResponse | null>(null);
  meRef.current = me;

  const applyMe = useCallback(async (nextMe: MeResponse) => {
    // `restoreDEK` drops a key that no longer fits this vault (for example after a restore).
    const dek = await restoreDEK(nextMe);
    const name = await decryptDisplayName(nextMe, dek);
    setMe(nextMe);
    setUser(meToAuthUser(nextMe, name));
    setVaultStatus(toVaultStatus(nextMe, dek));
    setStatus("authenticated");
  }, []);

  const completeVaultUnlock = useCallback(async (dek: CryptoKey, nextMe?: MeResponse) => {
    const activeMe = nextMe ?? meRef.current;
    if (!activeMe) {
      throw new Error("Not signed in.");
    }
    await writeDEK(dek, activeMe);
    const name = await decryptDisplayName(activeMe, dek);
    setMe(activeMe);
    setUser(meToAuthUser(activeMe, name));
    setVaultStatus("unlocked");
    setStatus("authenticated");
  }, []);

  const setVaultLocked = useCallback((nextMe: MeResponse) => {
    setMe(nextMe);
    setUser(meToAuthUser(nextMe, null));
    setVaultStatus("locked");
    setStatus("authenticated");
  }, []);

  const completeLogin = useCallback(
    async (tokens: TokenPair, ctx: UnlockContext = {}): Promise<void> => {
      applyTokenPair(tokens);
      const nextMe = await fetchMe(tokens.sessionToken);
      // A key kept from before a reload or a token change stays in use as it is. The kept copy
      // is non-extractable, so it must not go through `completeVaultUnlock`, which stores a key.
      const result = (await restoreDEK(nextMe)) ? null : await tryAutoUnlock(nextMe, ctx);
      if (result?.kind === "unlocked") {
        await completeVaultUnlock(result.dek, nextMe);
        return;
      }
      await applyMe(nextMe);
    },
    [applyMe, completeVaultUnlock]
  );

  const completeVaultSetup = useCallback(
    async (passphrase: string, recoveryPhrase: string): Promise<void> => {
      setVaultSetupInProgress(true);
      try {
        const created = await setupVault(await getSessionToken(), passphrase, recoveryPhrase);
        await completeVaultUnlock(created.dek, created.me);
      } finally {
        setVaultSetupInProgress(false);
      }
    },
    [completeVaultUnlock]
  );

  // Lives in the provider, not the Backup screen, so leaving that screen cannot leave the old
  // key in use once the server has swapped in the backup's vault.
  const restoreJobRef = useRef<string | null>(null);
  const watchRestore = useCallback(
    (jobId: string, onDone?: (job: JobApi) => void) => {
      if (restoreJobRef.current === jobId) {
        return;
      }
      restoreJobRef.current = jobId;

      const poll = async (): Promise<void> => {
        if (restoreJobRef.current !== jobId) {
          return;
        }
        let job: JobApi;
        try {
          job = await fetchJob(jobId);
        } catch {
          setTimeout(() => void poll(), RESTORE_POLL_MS);
          return;
        }
        if (job.status === "queued" || job.status === "running") {
          setTimeout(() => void poll(), RESTORE_POLL_MS);
          return;
        }

        restoreJobRef.current = null;
        if (job.status === "completed") {
          invalidateAllAccountCaches();
          await clearDEK();
          setVaultLocked(await fetchMe(await getSessionToken()));
        }
        onDone?.(job);
      };
      void poll();
    },
    [setVaultLocked]
  );

  const clearSession = useCallback(() => {
    restoreJobRef.current = null;
    clearRefreshToken();
    clearSessionTokenCache();
    invalidateCreditCardCatalogBulk();
    void clearDEK();
    setMe(null);
    setUser(null);
    setVaultStatus("none");
    setStatus("anonymous");
  }, []);

  const updateDisplayName = useCallback((name: string | null) => {
    setUser((current) => (current ? { ...current, displayName: name } : current));
  }, []);

  const completeLoginRef = useRef(completeLogin);
  const clearSessionRef = useRef(clearSession);
  completeLoginRef.current = completeLogin;
  clearSessionRef.current = clearSession;

  useEffect(() => {
    setCachedAuthUser(user);
  }, [user]);

  // A restore started before a reload is still running on the server; pick it up again.
  useEffect(() => {
    if (status !== "authenticated") {
      return;
    }
    void fetchExportStatus()
      .then((backup) => {
        if (backup.activeImportJobId) {
          watchRestore(backup.activeImportJobId);
        }
      })
      .catch(() => undefined);
  }, [status, watchRestore]);

  useEffect(() => {
    void runAuthBootstrap({
      readRefreshToken,
      refreshSessionToken,
      completeLogin: (tokens) => completeLoginRef.current(tokens),
      // The stored session was refused on load: ended elsewhere, expired, or revoked.
      clearSession: () => {
        writeLoginNotice("session_ended");
        clearSessionRef.current();
      },
      setAnonymous: () => setStatus("anonymous"),
    });
  }, []);

  const login = useCallback(
    async (username: string, password: string): Promise<LoginResult> => {
      const result = await loginRequest(username, password);
      if (result.kind === "authenticated") {
        await completeLogin(result.tokens);
      }
      return result;
    },
    [completeLogin]
  );

  // Leaving ends in a full page load. That is the only way to be sure nothing of this user is
  // left in memory for the next one: the session token, the vault key, and every cached and
  // decrypted response.
  // Set once this tab starts leaving, so a second exit (a request failing because the session
  // just ended) cannot overwrite the reason given to the user.
  const leavingRef = useRef(false);
  const leave = useCallback(async (notice?: LoginNotice) => {
    endSession();
    // Wait for the stored key to be gone before the next person can sign in on this browser.
    await clearDEK();
    if (notice) {
      writeLoginNotice(notice);
    }
    window.location.replace(path.login);
  }, []);

  const logout = useCallback(
    async (notice?: LoginNotice) => {
      leavingRef.current = true;
      try {
        await logoutRequest();
      } catch {
        // Leave even when the server rejects the token.
      }
      await leave(notice);
    },
    [leave]
  );

  // The session can end without this tab asking: signed out elsewhere, password changed,
  // expired, or revoked. Requests would only keep failing, so go back to sign-in.
  const statusRef = useRef(status);
  statusRef.current = status;
  useEffect(() => {
    watchSession(() => {
      if (statusRef.current === "authenticated" && !leavingRef.current) {
        leavingRef.current = true;
        void leave("session_ended");
      }
    });
  }, [leave]);

  const value = useMemo(
    () => ({
      status,
      vaultStatus,
      user,
      me,
      login,
      logout,
      updateDisplayName,
      applyMe,
      completeLogin,
      completeVaultSetup,
      vaultSetupInProgress,
      completeVaultUnlock,
      watchRestore,
    }),
    [
      status,
      vaultStatus,
      user,
      me,
      login,
      logout,
      updateDisplayName,
      applyMe,
      completeLogin,
      completeVaultSetup,
      vaultSetupInProgress,
      completeVaultUnlock,
      watchRestore,
    ]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const context = useContext(AuthContext);
  if (!context) {
    throw new Error("useAuth must be used within AuthProvider");
  }
  return context;
}
