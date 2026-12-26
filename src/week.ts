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
  const percent = Math.round((100 * Math.abs(average - before)) / before);
  if (percent === 0) return "About the same as the week before";
  const text = difference(average, before, "the week before");
  return text.startsWith("About") ? text : `${text} (${percent}%)`;
}

/** "▲ 20 min more than yesterday" */
export function difference(now: number, before: number, than: string): string {
  const seconds = now - before;
  if (Math.abs(seconds) < 60) return `About the same as ${than}`;
  const [arrow, word] = seconds > 0 ? ["▲", "more"] : ["▼", "less"];
  return `${arrow} ${duration(Math.abs(seconds))} ${word} than ${than}`;
}

/**
 * The part of a day worth drawing: from an hour before the first use to the last use, and at
 * least `least` hours. Returns the first hour and the one after the last.
 */
export function activeHours(hours: Bucket[], least = 4): [number, number] {
  const used = hours.flatMap((h, i) => (sum(h.by_category) > 0 ? [i] : []));
  if (used.length === 0) return [0, hours.length];
  const last = Math.max(used[used.length - 1] + 1, Math.min(least, hours.length));
  return [Math.max(0, Math.min(used[0] - 1, last - least)), last];
}
