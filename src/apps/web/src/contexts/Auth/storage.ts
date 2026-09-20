const REFRESH_TOKEN_KEY = "ndb_refresh_token";

export function readRefreshToken(): string | null {
  try {
    return sessionStorage.getItem(REFRESH_TOKEN_KEY);
  } catch {
    return null;
  }
}

export function writeRefreshToken(token: string): void {
  sessionStorage.setItem(REFRESH_TOKEN_KEY, token);
}

export function clearRefreshToken(): void {
  sessionStorage.removeItem(REFRESH_TOKEN_KEY);
}

const LOGIN_NOTICE_KEY = "ndb_login_notice";

/** Why the user was sent to the sign-in page; shown there once, after the page reload. */
export type LoginNotice = "mfa_changed" | "recovery_codes" | "session_ended";

export function writeLoginNotice(notice: LoginNotice): void {
  sessionStorage.setItem(LOGIN_NOTICE_KEY, notice);
}

export function takeLoginNotice(): LoginNotice | null {
  const notice = sessionStorage.getItem(LOGIN_NOTICE_KEY);
  sessionStorage.removeItem(LOGIN_NOTICE_KEY);
  return notice as LoginNotice | null;
}
