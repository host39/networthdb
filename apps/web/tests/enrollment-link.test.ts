import { expect, test } from "@rstest/core";
import { takeEnrollmentFragment } from "@web/routes/enroll/landing";

function landing(address: string) {
  const location = new URL(address, "https://networthdb.example");
  const replacements: [unknown, string | URL | null | undefined][] = [];
  const history = {
    state: { idx: 1 },
    replaceState(state: unknown, _title: string, url?: string | URL | null) {
      replacements.push([state, url]);
      if (url) location.href = new URL(url, location).href;
    },
  };
  return { location, history, replacements };
}

test("clears a legacy enrollment fragment while preserving the route and history", () => {
  const page = landing("/enroll?from=admin#issued%2Dlink");
  expect(takeEnrollmentFragment(page)).toBe("issued-link");
  expect(page.replacements).toEqual([[{ idx: 1 }, "/enroll?from=admin"]]);
  expect(takeEnrollmentFragment(page)).toBe("");
});

test("leaves unrelated fragments alone", () => {
  const page = landing("/settings#account");
  expect(takeEnrollmentFragment(page)).toBe("");
  expect(page.replacements).toEqual([]);
});
