import { describe, expect, it } from "vitest";
import {
  addDays,
  axisTicks,
  clock,
  dayLabel,
  duration,
  isoDate,
  parseLimit,
  share,
  limitProgress,
} from "./format";

describe("duration", () => {
  it("uses hours and whole minutes", () => {
    expect(duration(0)).toBe("0 min");
    expect(duration(59)).toBe("under 1 min");
    expect(duration(60)).toBe("1 min");
    expect(duration(3599)).toBe("59 min");
    expect(duration(3600)).toBe("1 h");
    expect(duration(7500)).toBe("2 h 5 min");
  });
  it("never shows a negative time when clocks disagree", () => {
    expect(duration(-5)).toBe("0 min");
  });
});

describe("share", () => {
  it("rounds, but does not hide small parts", () => {
    expect(share(1, 4)).toBe("25%");
    expect(share(1, 1000)).toBe("under 1%");
    expect(share(0, 10)).toBe("0%");
  });
});

describe("axisTicks", () => {
  it("covers the largest value with at most five ticks", () => {
    for (const max of [0, 30, 240, 241, 3600, 3601, 20000, 86400]) {
      const ticks = axisTicks(max);
      expect(ticks[0]).toBe(0);
      expect(ticks[ticks.length - 1]).toBeGreaterThanOrEqual(max);
      expect(ticks.length).toBeGreaterThanOrEqual(2);
      expect(ticks.length).toBeLessThanOrEqual(5);
    }
    expect(axisTicks(3600)).toEqual([0, 900, 1800, 2700, 3600]);
  });
});

describe("parseLimit", () => {
  it("accepts minutes, treats empty as no limit and rejects the rest", () => {
    expect(parseLimit(" 90 ")).toBe(90);
    expect(parseLimit("")).toBeNull();
    for (const bad of ["0", "1441", "-5", "1.5", "abc", "1e2"]) {
      expect(parseLimit(bad)).toBeUndefined();
    }
  });
});

describe("dates", () => {
  it("steps across months, years and leap days", () => {
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2028-03-01", -1)).toBe("2028-02-29");
    expect(addDays("2026-03-08", 1)).toBe("2026-03-09");
  });
  it("formats local dates and times", () => {
    const at = new Date(2026, 0, 5, 9, 7);
    expect(isoDate(at)).toBe("2026-01-05");
    expect(clock(at.getTime() / 1000)).toBe("09:07");
    expect(dayLabel("2026-12-26")).toBe("Sat 26 Dec");
  });
});

describe("limitProgress", () => {
  it("says how much is left, and warns from 80%", () => {
    expect(limitProgress(600, 3600)).toEqual({ level: "fine", text: "50 min left" });
    expect(limitProgress(2880, 3600)).toEqual({ level: "near", text: "12 min left" });
  });
  it("says when the limit is reached and by how much it is passed", () => {
    expect(limitProgress(3600, 3600)).toEqual({ level: "reached", text: "Limit reached" });
    expect(limitProgress(4200, 3600)).toEqual({ level: "reached", text: "10 min over the limit" });
  });
});
