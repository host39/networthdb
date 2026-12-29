// What the Linux and Android apps answer themselves.

import type { ConnectRequest } from "@networthdb/contracts";
import { send } from "@web/api/client";
import { setSession } from "@web/session";

const DEVICE = "/device";

export async function connect(server: string): Promise<void> {
  const body: ConnectRequest = { server };
  await send(DEVICE, { method: "PUT", body });
  // Another server must never see the session of the one before.
  setSession(null);
}

export async function disconnect(discardLocalChanges = false): Promise<void> {
  const query = discardLocalChanges ? { discardLocalChanges } : undefined;
  await send(DEVICE, { method: "DELETE", query });
  // Another server must never see the session of the one before.
  setSession(null);
}
