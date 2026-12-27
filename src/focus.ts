import type { FocusSession } from "./api";

/** "24:05", or "1:05:00" from an hour on. */
export function countdown(seconds: number): string {
  const left = Math.max(0, Math.ceil(seconds));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(left / 3600);
  const m = Math.floor(left / 60) % 60;
  return h > 0 ? `${h}:${two(m)}:${two(left % 60)}` : `${m}:${two(left % 60)}`;
}

/** The session that runs at `now`, if there is one. */
export function running(sessions: FocusSession[], now: number): FocusSession | null {
  const newest = sessions[0];
  return newest && now < newest.end ? newest : null;
}

/** What was typed as a session's length: 1 to 240 minutes, or undefined if not valid. */
export function parseMinutes(text: string): number | undefined {
  const trimmed = text.trim();
  if (!/^\d+$/.test(trimmed)) return undefined;
  const minutes = Number(trimmed);
  return minutes >= 1 && minutes <= 240 ? minutes : undefined;
}
