import type { Bucket, ByCategory } from "./api";
import { duration } from "./format";

export const sum = (values: ByCategory) => Object.values(values).reduce((a, b) => a + b, 0);

/**
 * Average seconds on the days with recorded time, or null without any. A day that is not
 * over yet is left out, because it would pull the average down, unless it is all there is.
 */
export function averagePerDay(days: Bucket[], now: number): number | null {
  const used = days.filter((d) => sum(d.by_category) > 0);
  const over = used.filter((d) => d.end <= now);
  const counted = over.length > 0 ? over : used;
  if (counted.length === 0) return null;
  return counted.reduce((total, d) => total + sum(d.by_category), 0) / counted.length;
}

/** How this week's daily average compares with the week before, in words. */
export function comparison(average: number | null, before: number | null): string {
  if (average === null) return "";
  if (before === null) return "No week before this one to compare with yet";
  const difference = average - before;
  const percent = Math.round((100 * Math.abs(difference)) / before);
  if (Math.abs(difference) < 60 || percent === 0) return "About the same as the week before";
  const [arrow, word] = difference > 0 ? ["▲", "more"] : ["▼", "less"];
  return `${arrow} ${duration(Math.abs(difference))} ${word} than the week before (${percent}%)`;
}
