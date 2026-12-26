import { describe, expect, it } from "vitest";
import type { Bucket, ByCategory } from "./api";
import { activeHours, averagePerDay, comparison, difference } from "./week";

const DAY = 86400;
/** Days in a row from time 0 with this many seconds of use each. */
const days = (...seconds: number[]): Bucket[] =>
  seconds.map((s, i): Bucket => ({
    start: i * DAY,
    end: (i + 1) * DAY,
    by_category: (s > 0 ? { Games: s / 2, Work: s / 2 } : {}) as ByCategory,
    by_app: {},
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

describe("difference", () => {
  it("says how much more or less", () => {
    expect(difference(3600, 2400, "yesterday")).toBe("▲ 20 min more than yesterday");
    expect(difference(0, 2400, "yesterday")).toBe("▼ 40 min less than yesterday");
    expect(difference(2430, 2400, "yesterday")).toBe("About the same as yesterday");
  });
});

describe("activeHours", () => {
  /** A day with use in these hours. */
  const day = (...hours: number[]) =>
    days(...Array.from({ length: 24 }, (_, h) => (hours.includes(h) ? 600 : 0)));

  it("starts an hour before the first use and ends after the last", () => {
    expect(activeHours(day(9, 12, 20))).toEqual([8, 21]);
    expect(activeHours(day(0, 23))).toEqual([0, 24]);
  });
  it("shows at least 4 hours, also at the edges of the day", () => {
    expect(activeHours(day(22, 23))).toEqual([20, 24]);
    expect(activeHours(day(0))).toEqual([0, 4]);
    expect(activeHours(day(3))).toEqual([0, 4]);
  });
  it("shows a whole day without use", () => {
    expect(activeHours(day())).toEqual([0, 24]);
  });
});
