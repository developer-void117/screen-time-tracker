import { describe, expect, it } from "vitest";
import type { Bucket, ByCategory } from "./api";
import { averagePerDay, comparison } from "./week";

const DAY = 86400;
/** Days in a row from time 0 with this many seconds of use each. */
const days = (...seconds: number[]): Bucket[] =>
  seconds.map((s, i): Bucket => ({
    start: i * DAY,
    end: (i + 1) * DAY,
    by_category: (s > 0 ? { Games: s / 2, Work: s / 2 } : {}) as ByCategory,
  }));

describe("averagePerDay", () => {
  it("skips days without use and the day that is not over", () => {
    expect(averagePerDay(days(3600, 0, 7200, 60), 3 * DAY + 100)).toBe(5400);
    expect(averagePerDay(days(3600, 0, 7200, 60), 4 * DAY)).toBe(3620);
  });
  it("uses an unfinished day when it is the only one", () => {
    expect(averagePerDay(days(0, 600), DAY + 700)).toBe(600);
    expect(averagePerDay(days(0, 0), DAY)).toBeNull();
  });
});

describe("comparison", () => {
  it("says how much more or less", () => {
    expect(comparison(9000, 7200)).toBe("▲ 30 min more than the week before (25%)");
    expect(comparison(3600, 7200)).toBe("▼ 1 h less than the week before (50%)");
    expect(comparison(7230, 7200)).toBe("About the same as the week before");
    expect(comparison(36060, 36000)).toBe("About the same as the week before");
  });
  it("copes with missing weeks", () => {
    expect(comparison(3600, null)).toBe("No week before this one to compare with yet");
    expect(comparison(null, 3600)).toBe("");
  });
});
