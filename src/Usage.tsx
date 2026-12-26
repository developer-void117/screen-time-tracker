import { useState } from "react";
import { AppIcon } from "./AppIcon";
import { api, type AppUsage, type Summary } from "./api";
import { addDays, CATEGORIES, clock, dayLabel, duration, isoDate, share } from "./format";
import { Icon } from "./icons";
import { colour, StackedBars, type Bar } from "./StackedBars";
import { usePolled } from "./usePolled";
import { averagePerDay, comparison } from "./week";

const FIRST_APPS = 8;

function AppList({ apps, showLimits }: { apps: AppUsage[]; showLimits: boolean }) {
  const [all, setAll] = useState(false);
  const longest = apps[0]?.seconds ?? 1;
  return (
    <>
      <ol className="apps">
        {(all ? apps : apps.slice(0, FIRST_APPS)).map((a) => (
          <li key={a.app_id}>
            <AppIcon app={a} />
            <div className="app-name">
              {a.name}
              <span className="muted">
                {a.category}
                {showLimits &&
                  a.limit_minutes !== null &&
                  (a.seconds >= a.limit_minutes * 60
                    ? ` · limit of ${duration(a.limit_minutes * 60)} reached`
                    : ` · limit ${duration(a.limit_minutes * 60)}`)}
              </span>
            </div>
            <div className="track">
              <div
                style={{
                  width: `${(100 * a.seconds) / longest}%`,
                  background: colour(a.category),
                }}
              />
            </div>
            <span className="number">{duration(a.seconds)}</span>
          </li>
        ))}
      </ol>
      {apps.length > FIRST_APPS && (
        <button onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${apps.length} apps`}
        </button>
      )}
    </>
  );
}

/** Each category's share of the time, as one bar and in words. */
function CategoryShares({ summary }: { summary: Summary }) {
  const used = CATEGORIES.filter((c) => (summary.by_category[c] ?? 0) > 0);
  return (
    <section className="card">
      <h2>Where your time went</h2>
      <div className="shares" aria-hidden="true">
        {used.map((c) => (
          <span key={c} style={{ flexGrow: summary.by_category[c], background: colour(c) }} />
        ))}
      </div>
      <ul className="totals">
        {used.map((c) => (
          <li key={c}>
            <span className="muted">
              <span className="swatch" style={{ background: colour(c) }} /> {c}
            </span>
            <b>{duration(summary.by_category[c])}</b>
            <span className="muted">{share(summary.by_category[c], summary.total)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The week at a glance: daily average against the week before, top app and total. */
function WeekTiles({ week, before }: { week: Summary; before: Summary }) {
  const now = Date.now() / 1000;
  const average = averagePerDay(week.buckets, now);
  const top = week.apps[0];
  return (
    <div className="tiles">
      <section className="card accent">
        <h2>
          <Icon name="average" /> Average per day
        </h2>
        <p className="hero">{duration(average ?? 0)}</p>
        <p>{comparison(average, averagePerDay(before.buckets, now))}</p>
      </section>
      <section className="card">
        <h2>
          <Icon name="top" /> Most used app
        </h2>
        <p className="figure with-icon">
          <AppIcon app={top} />
          {top.name}
        </p>
        <p className="muted">
          <span className="swatch" style={{ background: colour(top.category) }} />{" "}
          {duration(top.seconds)}, {share(top.seconds, week.total)} of your time
        </p>
      </section>
      <section className="card">
        <h2>
          <Icon name="total" /> Total, 7 days
        </h2>
        <p className="figure">{duration(week.total)}</p>
        <p className="muted">
          {before.total > 0 ? `${duration(before.total)} the week before` : "Nothing recorded the week before"}
        </p>
      </section>
    </div>
  );
}

/** The Dashboard page (seven days by date) and the Today page (one day by hour). */
export function Usage({ range }: { range: "day" | "week" }) {
  // The last day shown; null follows today, also past midnight.
  const [end, setEnd] = useState<string | null>(null);
  const { data: loaded, error } = usePolled(async () => {
    if (range === "day") return { data: await api.day(end), before: null };
    const data = await api.week(end);
    return { data, before: await api.week(addDays(data.from, -1)) };
  }, end ?? "");
  const step = range === "day" ? 1 : 7;

  function move(days: number) {
    const today = isoDate(new Date());
    const to = addDays(end ?? today, days);
    setEnd(to >= today ? null : to);
  }

  if (!loaded) return <p className="muted">{error ? `Could not load: ${error}` : "Loading…"}</p>;
  const { data, before } = loaded;

  const bars: Bar[] = data.buckets.map((b, i) => {
    if (range === "week") {
      const day = dayLabel(addDays(data.from, i));
      return { label: day, title: day, values: b.by_category };
    }
    const from = clock(b.start);
    return {
      label: i % 3 === 0 ? from : "",
      title: `${from}–${clock(b.end)}`,
      values: b.by_category,
    };
  });
  const heading =
    range === "day"
      ? end === null
        ? "Today"
        : dayLabel(data.to)
      : `${dayLabel(data.from)} – ${dayLabel(data.to)}`;

  return (
    <>
      <div className="heading">
        <h1>{heading}</h1>
        <div className="nav-buttons">
          <button onClick={() => move(-step)} aria-label={`Previous ${range}`}>
            ‹
          </button>
          <button onClick={() => move(step)} disabled={end === null} aria-label={`Next ${range}`}>
            ›
          </button>
          {end !== null && (
            <button onClick={() => setEnd(null)}>
              {range === "day" ? "Back to today" : "Back to this week"}
            </button>
          )}
        </div>
      </div>
      {error && <p className="problem">Could not refresh: {error}</p>}
      {range === "day" && (
        <section className="card accent">
          <h2>
            <Icon name="Today" /> Total screen time
          </h2>
          <p className="hero">{duration(data.total)}</p>
        </section>
      )}
      {data.total === 0 ? (
        <section className="card">
          <p>Nothing recorded {range === "day" ? "on this day" : "in these days"} yet.</p>
        </section>
      ) : (
        <>
          {before && <WeekTiles week={data} before={before} />}
          <section className="card">
            <h2>{range === "day" ? "By hour" : "Screen time by date"}</h2>
            <StackedBars
              bars={bars}
              name={range === "day" ? "Screen time by hour" : "Screen time by day"}
              unit={range === "day" ? "Time" : "Day"}
              showTotals={range === "week"}
            />
          </section>
          <CategoryShares summary={data} />
          <section className="card">
            <h2>Most used apps</h2>
            <AppList apps={data.apps} showLimits={range === "day"} />
          </section>
          {data.background.length > 0 && (
            <section className="card">
              <h2>Open in the background</h2>
              <p className="muted note">
                Running while you used another app. Not part of your screen time.
              </p>
              <AppList apps={data.background} showLimits={false} />
            </section>
          )}
        </>
      )}
    </>
  );
}
