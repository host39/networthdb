// The device token of the last sign-in, for each server and username. With it, a stranger who
// guesses passwords cannot lock the person out on this device. It opens nothing, so it stays after
// signing out. Never log it.

import { z } from "zod";

const KEY = "networthdb.devices";
const devicesSchema = z.record(z.string(), z.string());

const entry = (server: string, username: string) =>
  `${new URL(server).origin} ${username.trim().toLowerCase()}`;

function read(): Record<string, string> {
  try {
    return devicesSchema.parse(JSON.parse(localStorage.getItem(KEY) ?? "{}"));
  } catch {
    return {};
  }
}

export function deviceToken(server: string, username: string): string | undefined {
  return read()[entry(server, username)];
}

export function keepDevice(server: string, username: string, token: string): void {
  localStorage.setItem(KEY, JSON.stringify({ ...read(), [entry(server, username)]: token }));
}
