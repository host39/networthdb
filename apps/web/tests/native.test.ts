import { describe, expect, it } from "@rstest/core";
import { readAnswer } from "@web/native";
import { isExposed } from "@web/utils/server";

function answer(status: number, type: string, body: string): ArrayBuffer {
  const text = new TextEncoder();
  return new Uint8Array([
    status >> 8,
    status & 255,
    type.length,
    ...text.encode(type),
    ...text.encode(body),
  ]).buffer;
}

describe("answers of the app", () => {
  it("reads the status, the content type and the body", async () => {
    const response = readAnswer(answer(409, "application/json", '{"error":"Taken."}'));
    expect(response.status).toBe(409);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(await response.json()).toEqual({ error: "Taken." });
  });

  it("reads an answer without a body", async () => {
    const response = readAnswer(answer(204, "", ""));
    expect(response.status).toBe(204);
    expect(await response.text()).toBe("");
  });
});

describe("addresses that are not encrypted", () => {
  it.each([
    "https://money.example.com",
    "http://localhost:3000",
    "http://192.168.1.20",
    "http://100.100.4.2",
    "http://[::1]:3000",
    "not an address",
  ])("lets %s pass", (address) => expect(isExposed(address)).toBe(false));

  it.each(["http://money.example.com", "http://8.8.8.8", "http://172.32.0.1"])(
    "warns about %s",
    (address) => expect(isExposed(address)).toBe(true)
  );
});
