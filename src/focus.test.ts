import { expect, test } from "vitest";
import type { FocusSession } from "./api";
import { countdown, parseMinutes, running } from "./focus";

test("the countdown rounds up and never goes below zero", () => {
  expect(countdown(25 * 60)).toBe("25:00");
  expect(countdown(64.2)).toBe("1:05");
  expect(countdown(3900)).toBe("1:05:00");
  expect(countdown(-3)).toBe("0:00");
});

test("only a session that has not ended is running", () => {
  const session = { start: 100, end: 200 } as FocusSession;
  expect(running([session], 199)).toBe(session);
  expect(running([session], 200)).toBeNull();
  expect(running([], 0)).toBeNull();
});

test("a session lasts 1 to 240 whole minutes", () => {
  expect(parseMinutes(" 40 ")).toBe(40);
  for (const bad of ["", "0", "241", "2.5", "ten"]) expect(parseMinutes(bad)).toBeUndefined();
});
