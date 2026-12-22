// What the Linux and Android apps answer themselves.

import {
  type ConnectRequest,
  detailsResponseSchema,
  deviceStatusSchema,
} from "@networthdb/contracts";
import { request, send } from "@web/api/client";
import { queryClient } from "@web/api/queries";
import { setSession } from "@web/session";

const DEVICE = "/device";

export async function deviceStatus() {
  return (await request(detailsResponseSchema(deviceStatusSchema), DEVICE)).data;
}

export async function connect(server: string): Promise<void> {
  const body: ConnectRequest = { server };
  await send(DEVICE, { method: "PUT", body });
  await changed();
}

export async function disconnect(): Promise<void> {
  await send(DEVICE, { method: "DELETE" });
  await changed();
}

async function changed(): Promise<void> {
  // Another server must never see the session of the one before.
  setSession(null);
  await queryClient.resetQueries();
}
