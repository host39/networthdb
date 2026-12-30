// Sign-in, second factors, sessions, access tokens and accounts, all by RSAuth. Passwords use
// OPAQUE: they never leave this page.

import {
  type AccessTokenScope,
  accessTokenListBodySchema,
  authRoutes,
  bindToServer,
  codeForServer,
  createdAccessTokenBodySchema,
  enrollmentBodySchema,
  enrollPassword,
  isMfaChallenge,
  type MfaChallengeResponse,
  mfaChallengeBodySchema,
  newPasswordSchema,
  opaqueEnrollStartBodySchema,
  opaqueLoginStartBodySchema,
  opaquePasswordStartBodySchema,
  opaqueRegisterStartBodySchema,
  passkeyListBodySchema,
  recoveryCodesBodySchema,
  redeemPasswordRecovery,
  type SignInResponse,
  sessionListBodySchema,
  setupStatusBodySchema,
  signInBodySchema,
  startPasswordRecovery,
  totpSetupBodySchema,
  type UpdateUserRequest,
  type UserRole,
  userBodySchema,
  userListBodySchema,
  webauthnCreationBodySchema,
  webauthnRequestBodySchema,
} from "@rsauth/contracts";
import { hasCode, request, send } from "@web/api/client";
import { deviceToken, keepDevice } from "@web/api/devices";
import { serverAddress } from "@web/api/server";
import { log } from "@web/logging";
import { isNative } from "@web/native";
import { getSession, setSession } from "@web/session";
import { z } from "zod";

const at = (route: string) => `/api${route}`;

function post<T extends z.ZodType>(schema: T, route: string, body: unknown = {}, token?: string) {
  return request(schema, at(route), { method: "POST", body, token });
}

function command(route: string, method: "POST" | "DELETE", body?: unknown) {
  return send(at(route), { method, body });
}

/** Loaded when a password is used, not with the page. */
async function passwordClient() {
  const opaque = await import("@serenity-kit/opaque");
  await opaque.ready;
  return opaque.client;
}

function checkPassword(password: string, minimum: number): void {
  const checked = newPasswordSchema(minimum).safeParse(password);
  if (!checked.success) throw new Error(checked.error.issues[0]?.message);
}

/**
 * What the password opens besides the session: the key of an encrypted account in the apps. It
 * follows from the password, never goes to the server, and is forgotten with the page.
 */
let exportKeys: { current: string; next?: string } | null = null;

export function takeExportKeys() {
  const keys = exportKeys;
  exportKeys = null;
  return keys;
}

/** Proves the password. Answers what finishes the sign-in, or `null` when it is wrong. */
async function provePassword(username: string, password: string) {
  const server = await serverAddress();
  const client = await passwordClient();
  const { clientLoginState, startLoginRequest } = client.startLogin({ password });
  const started = await post(opaqueLoginStartBodySchema, authRoutes.opaqueLoginStart, {
    username,
    credentialRequest: startLoginRequest,
    device: deviceToken(server, username),
  });
  const loginResponse = started.data.credentialResponse;
  const login = client.finishLogin({ clientLoginState, loginResponse, password });
  if (!login) return null;
  const finish = {
    login: started.data.login,
    credentialFinalization: login.finishLoginRequest,
    serverProof: await bindToServer(server, login.sessionKey),
  };
  return { server, finish, exportKey: login.exportKey };
}

const username = () => getSession()?.user.username ?? "";

/** Confirms the password of who is signed in. Answers its export key. */
export async function confirmPassword(password: string): Promise<string> {
  const proof = await provePassword(username(), password);
  if (!proof) throw new Error("The password is wrong.");
  await command(authRoutes.opaqueConfirm, "POST", proof.finish);
  return proof.exportKey;
}

/** Starts a session once, whichever way the sign-in ended. */
function begin(session: SignInResponse): void {
  setSession({ token: session.token, user: session.user });
}

export async function setupStatus(signal?: AbortSignal) {
  return (await request(setupStatusBodySchema, at(authRoutes.setup), { signal })).data;
}

export type SecondStep = MfaChallengeResponse & {
  /** Moves the password to the server's current setup, once the step gave a session. */
  finish: (session: SignInResponse) => Promise<void>;
};

/** Signs in, or answers with the second step the account needs. */
export async function signIn(name: string, password: string): Promise<SecondStep | null> {
  const proof = await provePassword(name.trim(), password);
  if (!proof) throw new Error("Invalid username or password.");
  const { data } = await post(
    z.union([signInBodySchema, mfaChallengeBodySchema]),
    authRoutes.opaqueLoginFinish,
    proof.finish
  );
  if (data.device) keepDevice(proof.server, name, data.device);
  const finish = async (session: SignInResponse) => {
    const next = data.rekey && (await rekey(session.token, data.rekey, password));
    if (isNative()) exportKeys = { current: proof.exportKey, next: next || undefined };
    begin(session);
  };
  if (isMfaChallenge(data)) return { ...data, finish };
  await finish(data);
  return null;
}

/**
 * Registers the same password under the server's current setup. The old one works until then.
 * Answers the new export key.
 */
async function rekey(token: string, grant: string, password: string): Promise<string | undefined> {
  try {
    const client = await passwordClient();
    const { clientRegistrationState, registrationRequest } = client.startRegistration({
      password,
    });
    const started = await post(
      opaqueRegisterStartBodySchema,
      authRoutes.opaqueRekeyStart,
      { rekey: grant, registrationRequest },
      token
    );
    const { registrationRecord, exportKey } = client.finishRegistration({
      clientRegistrationState,
      registrationResponse: started.data.registrationResponse,
      password,
    });
    await send(at(authRoutes.opaqueRekeyFinish), {
      method: "POST",
      token,
      body: { registration: started.data.registration, registrationRecord },
    });
    return exportKey;
  } catch {
    log("warn", "web.auth.rekey.failed");
    return undefined;
  }
}

export async function verifyCode(step: SecondStep, code: string): Promise<void> {
  const body = { challenge: step.challenge, code: code.trim() };
  await step.finish((await post(signInBodySchema, authRoutes.mfaVerify, body)).data);
}

export async function verifyKey(step: SecondStep): Promise<void> {
  const { challenge } = step;
  const options = await post(webauthnRequestBodySchema, authRoutes.webauthnBegin, { challenge });
  const credential = await askKey(options.data);
  const session = await post(signInBodySchema, authRoutes.webauthnFinish, {
    challenge,
    credential,
  });
  await step.finish(session.data);
}

/** Creates an account and signs in. The first one needs the setup token. */
export async function register(input: {
  username: string;
  displayName: string;
  password: string;
  setupToken?: string;
}): Promise<void> {
  const { password, displayName, setupToken } = input;
  checkPassword(password, (await setupStatus()).passwordMinLength);
  const client = await passwordClient();
  const { clientRegistrationState, registrationRequest } = client.startRegistration({
    password,
  });
  const started = await post(opaqueRegisterStartBodySchema, authRoutes.opaqueRegisterStart, {
    username: input.username.trim(),
    registrationRequest,
  });
  const { registrationRecord } = client.finishRegistration({
    clientRegistrationState,
    registrationResponse: started.data.registrationResponse,
    password,
  });
  const session = await post(signInBodySchema, authRoutes.opaqueRegisterFinish, {
    registration: started.data.registration,
    displayName: displayName.trim(),
    setupToken: setupToken?.trim() || undefined,
    registrationRecord,
  });
  begin(session.data);
}

async function recoveryPost(route: string, body: unknown): Promise<unknown> {
  const response = await send(at(route), { method: "POST", body, token: "" });
  return response.json();
}

export const requestRecovery = (email: string) => startPasswordRecovery(recoveryPost, email);

export async function redeemRecovery(proof: { token: string } | { email: string; code: string }) {
  if ("token" in proof) return redeemPasswordRecovery(recoveryPost, proof);
  const code = await codeForServer(await serverAddress(), proof.code);
  if (!code) throw new Error("Enter the full code from your recovery email.");
  return redeemPasswordRecovery(recoveryPost, { email: proof.email, code });
}

/** Completes an administrator or email enrollment with RSAuth's local password client. */
export async function enroll(enrollment: string, password: string) {
  const setup = await setupStatus();
  const client = await passwordClient();
  let username = "";
  const result = await enrollPassword(
    async (route, body) => {
      const json = await recoveryPost(route, body);
      if (route === authRoutes.opaqueEnrollStart) {
        username = opaqueEnrollStartBodySchema.parse(json).data.username;
      }
      return json;
    },
    client,
    enrollment,
    password,
    setup.passwordMinLength
  );
  return { username, ...result };
}

/** Other sessions end; this one stays. Answers the export key of the new password. */
export async function changePassword(current: string, next: string): Promise<string> {
  checkPassword(next, (await setupStatus()).passwordMinLength);
  const server = await serverAddress();
  const client = await passwordClient();
  const login = client.startLogin({ password: current });
  const registration = client.startRegistration({ password: next });
  const { data } = await post(opaquePasswordStartBodySchema, authRoutes.opaquePasswordStart, {
    credentialRequest: login.startLoginRequest,
    registrationRequest: registration.registrationRequest,
    device: deviceToken(server, username()),
  });
  const proof = client.finishLogin({
    clientLoginState: login.clientLoginState,
    loginResponse: data.credentialResponse,
    password: current,
  });
  if (!proof) throw new Error("The current password is wrong.");
  const { registrationRecord, exportKey } = client.finishRegistration({
    clientRegistrationState: registration.clientRegistrationState,
    registrationResponse: data.registrationResponse,
    password: next,
  });
  await command(authRoutes.opaquePasswordFinish, "POST", {
    change: data.change,
    credentialFinalization: proof.finishLoginRequest,
    serverProof: await bindToServer(server, proof.sessionKey),
    registrationRecord,
  });
  return exportKey;
}

export async function signOut(discardLocalChanges = false): Promise<void> {
  // The session ends here even when the server cannot be told.
  const token = getSession()?.token;
  if (isNative()) {
    const query = discardLocalChanges ? { discardLocalChanges } : undefined;
    await send(at(authRoutes.logout), { method: "POST", query });
  } else {
    await command(authRoutes.logout, "POST").catch(() => undefined);
  }
  if (getSession()?.token === token) setSession(null);
}

export async function me(signal?: AbortSignal) {
  const token = getSession()?.token;
  const { data } = await request(userBodySchema, at(authRoutes.me), { signal });
  signal?.throwIfAborted();
  const session = getSession();
  const known = session?.user;
  if (
    session &&
    session.token === token &&
    known?.id === data.id &&
    (known.displayName !== data.displayName || known.role !== data.role)
  ) {
    setSession({ ...session, user: data });
  }
  return data;
}

export async function saveDisplayName(displayName: string): Promise<void> {
  await request(userBodySchema, at(authRoutes.me), { method: "PATCH", body: { displayName } });
}

export const listSessions = (signal?: AbortSignal) =>
  request(sessionListBodySchema, at(authRoutes.sessions), { signal });
export const endSession = (id: string) => command(authRoutes.session(id), "DELETE");
export const endOtherSessions = () => command(authRoutes.revokeOtherSessions, "POST");

export const listTokens = (signal?: AbortSignal) =>
  request(accessTokenListBodySchema, at(authRoutes.accessTokens), { signal });
export const createToken = async (input: {
  name: string;
  scopes: AccessTokenScope[];
  expiresInDays: number;
}) => (await post(createdAccessTokenBodySchema, authRoutes.accessTokens, input)).data;
export const deleteToken = (id: string) => command(authRoutes.accessToken(id), "DELETE");

export const listUsers = (signal?: AbortSignal) =>
  request(userListBodySchema, at(authRoutes.users), { query: { limit: 100 }, signal });
export const inviteUser = async (input: {
  username: string;
  displayName: string;
  role: UserRole;
}) => (await post(enrollmentBodySchema, authRoutes.inviteUser, input)).data;
export const resetPassword = async (id: string) =>
  (await post(enrollmentBodySchema, authRoutes.enrollUser(id))).data;
export const updateUser = (id: string, body: UpdateUserRequest) =>
  request(userBodySchema, at(authRoutes.user(id)), { method: "PATCH", body });
export const deleteUser = (id: string) => command(authRoutes.user(id), "DELETE");
export const unlockUser = (id: string) => command(authRoutes.unlockUser(id), "POST");
export const approveUser = (id: string) => command(authRoutes.approveUser(id), "POST");
export const rejectUser = (id: string) => command(authRoutes.rejectUser(id), "POST");

/** A code, or the answer of a security key. */
export type Proof = { code: string } | { credential: unknown };
/** Asks the person to confirm it is them. */
export type Ask = (again: boolean) => Promise<Proof>;

export function keysSupported(): boolean {
  // The apps do not run at the address the keys belong to.
  return !isNative() && typeof PublicKeyCredential === "function" && !!navigator.credentials;
}

type RequestOptions = z.output<typeof webauthnRequestBodySchema>["data"];

/** The options with a challenge that only this server accepts. */
async function bound<T extends { challenge: string }>(options: T): Promise<T> {
  const challenge = await bindToServer(await serverAddress(), options.challenge);
  return { ...options, challenge };
}

async function askKey(options: RequestOptions): Promise<unknown> {
  const answer = await navigator.credentials.get({
    publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(await bound(options)),
  });
  if (!(answer instanceof PublicKeyCredential)) throw new Error("No key answered.");
  return answer.toJSON();
}

export async function keyProof(): Promise<Proof> {
  const options = await post(webauthnRequestBodySchema, authRoutes.webauthnStepUpBegin);
  return { credential: await askKey(options.data) };
}

async function stepUp(proof: Proof): Promise<void> {
  const route = "code" in proof ? authRoutes.mfaStepUp : authRoutes.webauthnStepUpFinish;
  await command(route, "POST", proof);
}

/** Runs a change that a session may only make shortly after confirming a second factor. */
export async function stepped<T>(ask: Ask, change: () => Promise<T>): Promise<T> {
  try {
    return await change();
  } catch (error) {
    if (!hasCode(error, "STEP_UP_REQUIRED")) throw error;
    await stepUp(await ask(false));
    return change();
  }
}

/** Runs a change that a session may only make shortly after confirming the password. */
export async function confirmed<T>(
  confirm: () => Promise<void>,
  change: () => Promise<T>
): Promise<T> {
  try {
    return await change();
  } catch (error) {
    if (!hasCode(error, "REAUTH_REQUIRED")) throw error;
    await confirm();
    return change();
  }
}

/** Runs a change that takes a proof of its own, and the session's confirmation before it. */
export async function proven<T>(ask: Ask, change: (proof: Proof) => Promise<T>): Promise<T> {
  const proof = await ask(false);
  try {
    return await change(proof);
  } catch (error) {
    if (!hasCode(error, "STEP_UP_REQUIRED")) throw error;
    await stepUp(proof);
    // Every code works once.
    return change(await ask(true));
  }
}

/** `challenge` is the one of a sign-in that must add a factor first. */
export const beginTotp = async (challenge?: string) =>
  (await post(totpSetupBodySchema, authRoutes.totpBegin, { challenge })).data;
export const confirmTotp = (code: string) =>
  command(authRoutes.totpConfirm, "POST", { code: code.trim() });

/** Ends a sign-in that had to add an authenticator app first. */
export async function confirmFirstTotp(step: SecondStep, code: string): Promise<void> {
  const body = { challenge: step.challenge, code: code.trim() };
  const response = await command(authRoutes.totpConfirm, "POST", body);
  await step.finish(signInBodySchema.parse(await response.json()).data);
}
export const removeTotp = (proof: Proof) => command(authRoutes.totp, "DELETE", proof);
export const newRecoveryCodes = async (proof: Proof) =>
  (await post(recoveryCodesBodySchema, authRoutes.recoveryCodes, proof)).data.codes;

export const listKeys = (signal?: AbortSignal) =>
  request(passkeyListBodySchema, at(authRoutes.passkeys), { signal });
export const removeKey = (id: string, proof: Proof) =>
  command(authRoutes.passkey(id), "DELETE", proof);

export async function addKey(label: string): Promise<void> {
  const options = await post(webauthnCreationBodySchema, authRoutes.webauthnRegisterBegin);
  const created = await navigator.credentials.create({
    publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(await bound(options.data)),
  });
  if (!(created instanceof PublicKeyCredential)) throw new Error("No key was registered.");
  await command(authRoutes.webauthnRegisterFinish, "POST", {
    credential: created.toJSON(),
    label: label.trim() || undefined,
  });
}
