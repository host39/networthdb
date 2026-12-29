import { detailsResponseSchema, deviceStatusSchema } from "@networthdb/contracts";
import { request } from "@web/api/client";
import { API_URL } from "@web/config";
import { isNative } from "@web/native";

/** What the Linux and Android apps say about themselves. */
export async function deviceStatus(signal?: AbortSignal) {
  return (await request(detailsResponseSchema(deviceStatusSchema), "/device", { signal })).data;
}

/**
 * Where the requests go. A sign-in counts only at this address, so it comes from the build or from
 * the person, never from a server.
 */
export async function serverAddress(): Promise<string> {
  if (!isNative()) {
    // Browsers only sign and hash there.
    if (!window.isSecureContext) throw new Error("Open this page with https to sign in.");
    return new URL(API_URL || window.location.origin, window.location.href).href;
  }
  const { server } = await deviceStatus();
  if (!server) throw new Error("Connect to a server first.");
  return server;
}
