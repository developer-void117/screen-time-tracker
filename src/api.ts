import { invoke } from "@tauri-apps/api/core";

export interface AppUsage {
  app_id: number;
  name: string;
  exe: string;
  category: string;
  seconds: number;
  limit_minutes: number | null;
  /** Left out of every list, chart and total, but still recorded. */
  hidden: boolean;
}

/** One app in front without interruption. */
export interface Segment {
  app_id: number;
  start: number;
  end: number;
}

/** One app over the last 30 days. */
export interface AppDetails {
  app: AppUsage;
  /** First day of `days`, YYYY-MM-DD. */
  from: string;
  /** Seconds on each day, the last one today. */
  days: number[];
  /** Seconds in each hour of the day, all days together. */
  hours: number[];
  longest_session: number;
}

export type ByCategory = Record<string, number>;

export interface Bucket {
  start: number;
  end: number;
  by_category: ByCategory;
  /** Seconds, keyed by app id. */
  by_app: Record<string, number>;
}

export interface Summary {
  from: string;
  to: string;
  total: number;
  apps: AppUsage[];
  /** Time apps were open behind another one. Not part of `total`. */
  background: AppUsage[];
  by_category: ByCategory;
  buckets: Bucket[];
  /** Most time in one go, without a break. */
  longest_stretch: number;
  /** The day before; for today only up to the same time of day. Null without any time then. */
  day_before: number | null;
  /** Which app was in front when. Empty for a week. */
  timeline: Segment[];
}

export type Theme = "system" | "light" | "dark";
export type Accent = "violet" | "blue" | "green" | "pink";

export interface Settings {
  idle_minutes: number;
  /** 0 is off. */
  break_minutes: number;
  weekly_summary: boolean;
  theme: Theme;
  accent: Accent;
  paused: boolean;
  autostart: boolean;
  version: string;
}

export interface Status {
  tracking: boolean;
  app_id: number | null;
  app: string | null;
  category: string | null;
  since: number | null;
  /** Seconds the current app was used today, this time included. */
  today: number;
  /** The dashboard itself is in front, which is not counted. */
  viewing: boolean;
  error: string | null;
}

/** Everything the dashboard can ask the tracker for. See commands.rs. */
export const api = {
  day: (date: string | null) => invoke<Summary>("day_summary", { date }),
  week: (endDate: string | null) => invoke<Summary>("week_summary", { endDate }),
  apps: () => invoke<AppUsage[]>("apps"),
  appDetails: (appId: number) => invoke<AppDetails>("app_details", { appId }),
  setAppHidden: (appId: number, hidden: boolean) =>
    invoke<void>("set_app_hidden", { appId, hidden }),
  /** RGBA pixels of a square icon; empty when the app has none. */
  appIcon: (appId: number) => invoke<ArrayBuffer>("app_icon", { appId }),
  setAppCategory: (appId: number, category: string) =>
    invoke<void>("set_app_category", { appId, category }),
  setAppLimit: (appId: number, minutes: number | null) =>
    invoke<void>("set_app_limit", { appId, minutes }),
  categoryLimits: () => invoke<Record<string, number>>("category_limits"),
  setCategoryLimit: (category: string, minutes: number | null) =>
    invoke<void>("set_category_limit", { category, minutes }),
  settings: () => invoke<Settings>("get_settings"),
  setIdleMinutes: (minutes: number) => invoke<void>("set_idle_minutes", { minutes }),
  setBreakMinutes: (minutes: number) => invoke<void>("set_break_minutes", { minutes }),
  setWeeklySummary: (enabled: boolean) => invoke<void>("set_weekly_summary", { enabled }),
  setTheme: (theme: Theme) => invoke<void>("set_theme", { theme }),
  setAccent: (accent: Accent) => invoke<void>("set_accent", { accent }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  setAutostart: (enabled: boolean) => invoke<void>("set_autostart", { enabled }),
  status: () => invoke<Status>("status"),
  exportCsv: (path: string, from: string, to: string) =>
    invoke<number>("export_csv", { path, from, to }),
  clearHistory: () => invoke<void>("clear_history"),
  /** The newer version, or null when this is the latest. */
  checkForUpdate: () => invoke<string | null>("check_for_update"),
  installUpdate: () => invoke<void>("install_update"),
};
