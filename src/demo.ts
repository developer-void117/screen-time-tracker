import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  AppDetails,
  AppUsage,
  Bucket,
  ByCategory,
  FocusSession,
  FocusTarget,
  Segment,
  Settings,
  Summary,
} from "./api";
import { addDays, isoDate } from "./format";

/** Made-up apps and times for working on the dashboard in a browser. Never in a release. */
const settings: Settings = {
  idle_minutes: 5,
  break_minutes: 120,
  weekly_summary: true,
  theme: "system",
  paused: false,
  autostart: true,
  version: "0.11.0",
};
const limits: Record<string, number> = { Games: 120 };

// [name, exe, category, limit, first hour, last hour, share of each hour]
type Row = [string, string, string, number | null, number, number, number];
const ROWS: Row[] = [
  ["Visual Studio Code", "Code.exe", "Work", null, 9, 13, 0.55],
  ["Google Chrome", "chrome.exe", "Browsing", null, 9, 22, 0.17],
  ["Hades II", "Hades2.exe", "Games", 90, 19, 21, 0.6],
  ["Discord", "Discord.exe", "Social", null, 12, 22, 0.08],
  ["VLC media player", "vlc.exe", "Entertainment", null, 21, 23, 0.4],
  ["Windows Terminal", "WindowsTerminal.exe", "Work", null, 10, 13, 0.15],
  ["Spotify", "Spotify.exe", "Entertainment", null, 14, 18, 0.05],
  ["Microsoft Excel", "EXCEL.EXE", "Work", null, 14, 16, 0.45],
  ["Notepad", "notepad.exe", "Other", null, 11, 15, 0.05],
  ["Idle", "", "Idle", null, 9, 23, 0.14],
];
const apps: AppUsage[] = ROWS.map(([name, exe, category, limit_minutes], i) => ({
  app_id: i + 1,
  name,
  exe,
  category,
  limit_minutes,
  seconds: 0,
  hidden: false,
}));

function hour(iso: string, h: number): number {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d, h).getTime() / 1000;
}

function used(app: number, day: string, h: number): number {
  const [, , , , first, last, share] = ROWS[app];
  const thisWeek = day >= addDays(isoDate(new Date()), -6);
  const busy = (thisWeek ? 0.55 : 0.45) + ((Number(day.slice(8)) * 5) % 9) * 0.06;
  const wobble = 0.7 + (((Number(day.slice(8)) * 7 + app * 5 + h * 3) % 10) / 10) * 0.6;
  return h >= first && h <= last ? Math.round(3600 * share * wobble * busy) : 0;
}

function summary(from: string, days: number): Summary {
  const seconds = apps.map(() => 0);
  const byHour: Bucket[] = [];
  const byDay: Bucket[] = [];
  const add = (to: ByCategory, category: string, s: number) => {
    if (s > 0) to[category] = (to[category] ?? 0) + s;
  };
  for (let d = 0; d < days; d++) {
    const day = addDays(from, d);
    const whole: Bucket = { start: hour(day, 0), end: hour(day, 24), by_category: {}, by_app: {} };
    for (let h = 0; h < 24; h++) {
      const bucket: Bucket = {
        start: hour(day, h),
        end: hour(day, h + 1),
        by_category: {},
        by_app: {},
      };
      const wanted = apps.map((_, i) => used(i, day, h));
      const fit = Math.min(1, 3500 / wanted.reduce((a, b) => a + b, 0));
      apps.forEach((a, i) => {
        const s = Math.round(wanted[i] * fit);
        seconds[i] += s;
        add(bucket.by_category, a.category, s);
        add(whole.by_category, a.category, s);
        add(bucket.by_app, String(a.app_id), s);
        add(whole.by_app, String(a.app_id), s);
      });
      byHour.push(bucket);
    }
    byDay.push(whole);
  }
  const by_category: ByCategory = {};
  apps.forEach((a, i) => add(by_category, a.category, seconds[i]));
  return {
    from,
    to: addDays(from, days - 1),
    total: seconds.reduce((a, b) => a + b, 0),
    apps: apps
      .map((a, i) => ({ ...a, seconds: seconds[i] }))
      .filter((a) => a.seconds > 0 && !a.hidden)
      .sort((a, b) => b.seconds - a.seconds),
    background: apps
      .map((a, i) => ({ ...a, seconds: [5, 7, 0, 9, 0, 3, 6, 0, 0][i] * 2400 * days }))
      .filter((a) => a.seconds > 0 && !a.hidden)
      .sort((a, b) => b.seconds - a.seconds),
    by_category,
    buckets: days === 1 ? byHour : byDay,
    longest_stretch: 6900,
    day_before: null,
    timeline: [],
  };
}

/** Each hour's apps one after another, in two rounds. */
function timeline(day: string): Segment[] {
  const segments: Segment[] = [];
  for (let h = 0; h < 24; h++) {
    let at = hour(day, h) + 120;
    for (let round = 0; round < 2; round++) {
      apps.forEach((a, i) => {
        const seconds = used(i, day, h) / 2;
        if (seconds < 60) return;
        segments.push({ app_id: a.app_id, start: at, end: at + seconds });
        at += seconds;
      });
    }
  }
  return segments;
}

const focus: FocusSession[] = [
  [2, 25, "Work", 1320, [4, 120], [10, 60]],
  [26, 50, "Work", 2100, [2, 540], [4, 360]],
].map(([hoursAgo, minutes, name, on_target, ...rest], i) => {
  const start = Math.floor(Date.now() / 1000) - Number(hoursAgo) * 3600;
  const elsewhere = (rest as number[][]).map(([id, seconds]) => ({ ...apps[id - 1], seconds }));
  return {
    id: 2 - i,
    start,
    end: start + Number(minutes) * 60,
    target: { category: String(name), app_id: null },
    name: String(name),
    on_target: Number(on_target),
    total: elsewhere.reduce((sum, a) => sum + a.seconds, Number(on_target)),
    elsewhere,
  };
});

function details(appId: number, today: string): AppDetails {
  const from = addDays(today, -29);
  const days = Array.from({ length: 30 }, (_, d) =>
    Array.from({ length: 24 }, (_, h) => used(appId - 1, addDays(from, d), h)),
  );
  const add = (a: number, b: number) => a + b;
  const perDay = days.map((d) => d.reduce(add, 0));
  return {
    app: { ...apps[appId - 1], seconds: perDay.reduce(add, 0) },
    from,
    days: perDay,
    hours: Array.from({ length: 24 }, (_, h) => days.map((d) => d[h]).reduce(add, 0)),
    longest_session: 5400,
  };
}

export function install() {
  const today = isoDate(new Date());
  mockIPC((command, payload) => {
    const args = (payload ?? {}) as Record<string, never>;
    const app = apps.find((a) => a.app_id === args.appId);
    switch (command) {
      case "day_summary": {
        const day = args.date ?? today;
        return {
          ...summary(day, 1),
          day_before: summary(addDays(day, -1), 1).total,
          timeline: timeline(day),
        };
      }
      case "week_summary":
        return summary(addDays(args.endDate ?? today, -6), 7);
      case "apps":
        return [...summary(addDays(today, -6), 7).apps, ...apps.filter((a) => a.hidden)];
      case "app_details":
        return details(args.appId, today);
      case "set_app_hidden":
        if (app) app.hidden = args.hidden;
        return;
      case "app_icon":
        return new ArrayBuffer(0);
      case "set_app_category":
        if (app) app.category = args.category;
        return;
      case "set_app_limit":
        if (app) app.limit_minutes = args.minutes;
        return;
      case "category_limits":
        return { ...limits };
      case "set_category_limit":
        if (args.minutes === null) delete limits[args.category];
        else limits[args.category] = args.minutes;
        return;
      case "get_settings":
        return { ...settings };
      case "set_idle_minutes":
        settings.idle_minutes = args.minutes;
        return;
      case "set_break_minutes":
        settings.break_minutes = args.minutes;
        return;
      case "set_weekly_summary":
        settings.weekly_summary = args.enabled;
        return;
      case "set_theme":
        settings.theme = args.theme;
        return;
      case "set_paused":
        settings.paused = args.paused;
        return;
      case "set_autostart":
        settings.autostart = args.enabled;
        return;
      case "focus_sessions":
        return focus.map((f) => ({ ...f }));
      case "start_focus": {
        // Starts five minutes in, to have something to show.
        const target = args.target as FocusTarget;
        const start = Math.floor(Date.now() / 1000) - 300;
        focus.unshift({
          ...focus[0],
          id: focus.length + 1,
          start,
          end: start + args.minutes * 60,
          target,
          name: target.category ?? apps.find((a) => a.app_id === target.app_id)!.name,
          on_target: 240,
          total: 300,
          elsewhere: [{ ...apps[3], seconds: 60 }],
        });
        return;
      }
      case "stop_focus":
        focus[0].end = Math.floor(Date.now() / 1000);
        return;
      case "check_for_update":
        return "0.12.0";
      case "status":
        return {
          tracking: !settings.paused,
          app_id: 3,
          app: "Hades II",
          category: "Games",
          since: Math.floor(Date.now() / 1000) - 12 * 60,
          today: 84 * 60,
          error: null,
        };
      default:
        throw `not available in the browser preview: ${command}`;
    }
  });
}
