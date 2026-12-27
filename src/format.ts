/** Categories in the fixed order they are coloured and stacked. Same list as categories.rs. */
export const CATEGORIES = [
  "Games",
  "Work",
  "Browsing",
  "Social",
  "Entertainment",
  "Other",
] as const;

/** Time with the screen on but no app in use. Not a category to choose for an app. */
export const IDLE = "Idle";

/** Everything a chart can show, in the order it is stacked. */
export const SHOWN = [...CATEGORIES, IDLE] as const;

export function colour(category: string): string {
  return `var(--${category.toLowerCase()})`;
}

/** "2 h 5 min", "12 min", "under 1 min". */
export function duration(seconds: number): string {
  const minutes = Math.floor(Math.max(0, seconds) / 60);
  if (minutes === 0) return seconds > 0 ? "under 1 min" : "0 min";
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

/** "24%", and never "0%" for something that did happen. */
export function share(part: number, whole: number): string {
  const percent = Math.round((100 * part) / whole);
  return percent === 0 && part > 0 ? "under 1%" : `${percent}%`;
}

/** Where a daily limit stands. "near" starts at 80%. */
export function limitProgress(
  used: number,
  limit: number,
): { level: "fine" | "near" | "reached"; text: string } {
  if (used >= limit) {
    const over = used - limit;
    return {
      level: "reached",
      text: over < 60 ? "Limit reached" : `${duration(over)} over the limit`,
    };
  }
  return { level: used >= 0.8 * limit ? "near" : "fine", text: `${duration(limit - used)} left` };
}

/** Evenly spaced axis values from 0 to just past `max` seconds, at most 5 of them. */
export function axisTicks(max: number): number[] {
  const steps = [1, 5, 15, 30, 60, 120, 180, 240, 360].map((m) => m * 60);
  const step = steps.find((s) => max <= s * 4) ?? steps[steps.length - 1];
  const count = Math.max(1, Math.ceil(max / step));
  return Array.from({ length: count + 1 }, (_, i) => i * step);
}

/** What the user typed as a daily limit: minutes, null for none, or undefined if not valid. */
export function parseLimit(text: string): number | null | undefined {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  if (!/^\d+$/.test(trimmed)) return undefined;
  const minutes = Number(trimmed);
  return minutes >= 1 && minutes <= 1440 ? minutes : undefined;
}

/** Local date as YYYY-MM-DD. */
export function isoDate(date: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

/** Midday, so clock changes at midnight can never move it to another day. */
function midday(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d, 12);
}

export function addDays(iso: string, days: number): string {
  const date = midday(iso);
  date.setDate(date.getDate() + days);
  return isoDate(date);
}

/** "Sat 26 Dec" */
export function dayLabel(iso: string): string {
  const date = midday(iso);
  const part = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat("en", options).format(date);
  return `${part({ weekday: "short" })} ${date.getDate()} ${part({ month: "short" })}`;
}

/** "14:00" in local time. */
export function clock(unixSeconds: number): string {
  const date = new Date(unixSeconds * 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}
