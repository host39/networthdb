import { patchMeWithToken, setRecoveryEmail, withSessionToken } from "@web/utils/api/routes/auth";
import type {
  AuthUser,
  MeResponse,
  PatchMePayload,
  TokenPair,
} from "@web/utils/api/routes/auth/types";
import { resolveStoredField } from "@web/utils/crypto/client-settings";
import { readDEK } from "@web/utils/crypto/session";

type ProfileChanges = {
  name: string;
  username: string;
  recoveryEmail: string;
  nameChanged: boolean;
  usernameChanged: boolean;
  wantsRecovery: boolean;
};

export function profileChanges(
  user: AuthUser,
  name: string,
  username: string,
  recoveryEmail: string
): ProfileChanges {
  const trimmedName = name.trim();
  const trimmedUsername = username.trim();
  const trimmedRecovery = recoveryEmail.trim();

  return {
    name: trimmedName,
    username: trimmedUsername,
    recoveryEmail: trimmedRecovery,
    nameChanged: trimmedName !== (user.displayName ?? ""),
    usernameChanged: trimmedUsername !== user.username,
    wantsRecovery: trimmedRecovery.length > 0,
  };
}

type SaveOptions = {
  encryptName: boolean;
  /** The login password; the server asks for it to change the username or recovery email. */
  password?: string;
  completeLogin: (tokens: TokenPair) => Promise<unknown>;
  updateDisplayName: (name: string | null) => void;
  applyMe: (me: MeResponse) => Promise<void>;
};

async function saveIdentity(changes: ProfileChanges, options: SaveOptions): Promise<void> {
  const payload: PatchMePayload = {};
  if (changes.nameChanged) {
    payload.displayName = changes.name
      ? await resolveStoredField(await readDEK(), changes.name, options.encryptName)
      : null;
  }
  if (changes.usernameChanged) {
    payload.username = changes.username;
    payload.currentPassword = options.password;
  }

  // Changing the username signs every session out; the reply carries this tab's new tokens.
  const tokens = await withSessionToken((sessionToken) => patchMeWithToken(sessionToken, payload));
  if (tokens) {
    await options.completeLogin(tokens);
  } else {
    options.updateDisplayName(changes.name || null);
  }
}

/** Saves the changed profile fields, or reports that the login password is needed first. */
export async function saveProfile(
  changes: ProfileChanges,
  options: SaveOptions
): Promise<"saved" | "password_required"> {
  if ((changes.usernameChanged || changes.wantsRecovery) && !options.password) {
    return "password_required";
  }

  if (changes.nameChanged || changes.usernameChanged) {
    await saveIdentity(changes, options);
  }

  if (changes.wantsRecovery) {
    await options.applyMe(
      await setRecoveryEmail({
        recoveryEmail: changes.recoveryEmail,
        currentPassword: options.password ?? "",
      })
    );
  }

  return "saved";
}
