import { beforeEach, describe, expect, it } from "@rstest/core";
import { deviceToken, keepDevice } from "@web/api/devices";

const SERVER = "https://money.example.com";

const stored = new Map<string, string>();
Object.assign(globalThis, {
  localStorage: {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  },
});

describe("device tokens", () => {
  beforeEach(() => stored.clear());

  it("belong to a server and a username", () => {
    keepDevice(`${SERVER}/`, " Ada ", "one");
    keepDevice(SERVER, "ben", "two");
    expect(deviceToken(SERVER, "ada")).toBe("one");
    expect(deviceToken(SERVER, "ben")).toBe("two");
    expect(deviceToken("https://other.example.com", "ada")).toBeUndefined();
  });

  it("start again when the storage is damaged", () => {
    localStorage.setItem("networthdb.devices", "[1]");
    expect(deviceToken(SERVER, "ada")).toBeUndefined();
    keepDevice(SERVER, "ada", "one");
    expect(deviceToken(SERVER, "ada")).toBe("one");
  });
});
