import { AppIcon } from "./AppIcon";
import { AppLink } from "./AppLink";
import type { AppUsage, Summary } from "./api";
import { colour, duration, limitProgress } from "./format";

/** How much of each daily limit is used, the closest to its limit first. */
export function Limits(props: {
  day: Summary;
  apps: AppUsage[];
  categories: Record<string, number>;
}) {
  const { day, apps, categories } = props;
  const rows = [
    ...Object.entries(categories).map(([category, minutes]) => ({
      key: category,
      app: null,
      category,
      used: day.by_category[category] ?? 0,
      limit: minutes * 60,
    })),
    ...apps.flatMap((app) => {
      if (app.limit_minutes === null || app.hidden) return [];
      const used = day.apps.find((a) => a.app_id === app.app_id)?.seconds ?? 0;
      const limit = app.limit_minutes * 60;
      return [{ key: String(app.app_id), app, category: app.category, used, limit }];
    }),
  ].sort((a, b) => b.used / b.limit - a.used / a.limit);
  if (rows.length === 0) return null;

  return (
    <section className="card">
      <h2>Daily limits</h2>
      <ul className="limits">
        {rows.map(({ key, app, category, used, limit }) => {
          const { level, text } = limitProgress(used, limit);
          return (
            <li key={key}>
              {app ? (
                <AppIcon app={app} />
              ) : (
                <span className="avatar" aria-hidden="true">
                  <span className="swatch" style={{ background: colour(category) }} />
                </span>
              )}
              <div className="app-name">
                {app ? <AppLink app={app} /> : `All ${category}`}
                <span className="muted">
                  {duration(used)} of {duration(limit)}
                </span>
              </div>
              <span className={`limit-state ${level}`}>{text}</span>
              <div className="track">
                <div
                  className={level}
                  style={{ width: `${Math.min(100, (100 * used) / limit)}%` }}
                />
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
