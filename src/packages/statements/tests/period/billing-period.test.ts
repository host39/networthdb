import { describe, expect, test } from "bun:test";
import { estimateStart } from "@statements/period/billing-period";

describe("estimateStart", () => {
  test("estimateStart", () => {
    expect(estimateStart("2025-01-31")).toBe("2025-01-01");
    expect(estimateStart("2023-06-16")).toBe("2023-05-17");
  });
});
