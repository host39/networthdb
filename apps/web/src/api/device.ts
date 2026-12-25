// What the Linux and Android apps answer themselves.

import type { ConnectRequest } from "@networthdb/contracts";
import { send } from "@web/api/client";
import { queryClient } from "@web/api/queries";
import { setSession } from "@web/session";

const DEVICE = "/device";

export async function connect(server: string): Promise<void> {
  const body: ConnectRequest = { server };
  await send(DEVICE, { method: "PUT", body });
  await changed();
}

export async function disconnect(discardLocalChanges = false): Promise<void> {
  const query = discardLocalChanges ? { discardLocalChanges } : undefined;
  await send(DEVICE, { method: "DELETE", query });
  await changed();
}

async function changed(): Promise<void> {
  // Another server must never see the session of the one before.
  setSession(null);
  await queryClient.resetQueries();
}
