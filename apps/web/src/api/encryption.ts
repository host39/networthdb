// End-to-end encryption of the account. The apps hold the key (`packages/device`); the web only
// learns from the server that an account is encrypted.

import {
  type DeviceEncryption,
  type DeviceProgram,
  detailsResponseSchema,
  deviceEncryptionSchema,
  deviceProgramSchema,
  encryptionStatusSchema,
  type NewKeyRequest,
  type ProgramAccess,
  recoveryKeySchema,
  type SetProgramRequest,
  type UnlockRequest,
  type UnlockWayKind,
} from "@networthdb/contracts";
import { request, send } from "@web/api/client";
import { isNative } from "@web/native";

const DEVICE = "/device/encryption";

export const RELEASES = "https://github.com/host39/networthdb/releases";

/** In the web, an account is either not encrypted or `locked` for good. */
export async function getEncryption(signal?: AbortSignal): Promise<DeviceEncryption> {
  if (isNative()) {
    return (await request(detailsResponseSchema(deviceEncryptionSchema), DEVICE, { signal })).data;
  }
  const schema = detailsResponseSchema(encryptionStatusSchema);
  const { data } = await request(schema, "/api/v1/encryption", { signal });
  const state = data.kid ? "locked" : "off";
  return { state, isElsewhere: false, problem: null, unsent: 0, isRemembered: false, ways: [] };
}

/** Something happens without the person, so the page looks again soon. */
export function isMoving(encryption: DeviceEncryption | undefined): boolean {
  if (!encryption) return false;
  const { state, unsent } = encryption;
  return ["loading", "turning_on", "turning_off"].includes(state) || unsent > 0;
}

const post = (path: string, body: unknown = {}) =>
  send(`${DEVICE}${path}`, { method: "POST", body });

/** How a program on this computer uses the books, or `null` while none may. */
export async function getProgram(signal?: AbortSignal): Promise<DeviceProgram | null> {
  const schema = detailsResponseSchema(deviceProgramSchema.nullable());
  return (await request(schema, `${DEVICE}/program`, { signal })).data;
}

export function setProgram(access: ProgramAccess | null) {
  if (!access) return send(`${DEVICE}/program`, { method: "DELETE" });
  const body: SetProgramRequest = { access };
  return send(`${DEVICE}/program`, { method: "PUT", body });
}

export async function newRecoveryKey(): Promise<string> {
  const options = { method: "POST", body: {} } as const;
  const schema = detailsResponseSchema(recoveryKeySchema);
  return (await request(schema, `${DEVICE}/recovery-key`, options)).data.recoveryKey;
}

export const turnOn = (body: NewKeyRequest) => post("", body);
export const turnOff = () => send(DEVICE, { method: "DELETE" });
export const replaceKey = (body: NewKeyRequest) => send(`${DEVICE}/key`, { method: "PUT", body });
export const takeOver = () => post("/take-over");
export const stayOn = () => post("/stay-on");
export const believeOff = () => post("/believe-off");
export const reloadBooks = () => post("/reload-books");

export function unlock(kind: UnlockWayKind, secret: string, approveKey = false) {
  const body: UnlockRequest = { kind, secret };
  return post(approveKey ? "/unlock/approve-key" : "/unlock", body);
}

/** Takes the place of the way of its kind. */
export function addWay(kind: UnlockWayKind, secret: string) {
  const body: UnlockRequest = { kind, secret };
  return send(`${DEVICE}/ways`, { method: "PUT", body });
}

export const removeWay = (id: string) => send(`${DEVICE}/ways/${id}`, { method: "DELETE" });

/** The person proves that they wrote the key down by entering its end. */
export function knowsKey(key: string, entered: string): boolean {
  const plain = (text: string) => text.replace(/[^0-9a-z]/gi, "").toUpperCase();
  const end = plain(entered);
  return end.length >= 4 && plain(key).endsWith(end);
}
