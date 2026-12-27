import { useState } from "react";
import { Accent } from "./Accent";
import { AppIcon } from "./AppIcon";
import { AppLink } from "./AppLink";
import { api, type AppUsage, type Bucket, type Summary } from "./api";
import { addDays, clock, colour, dayLabel, duration, IDLE, isoDate, share } from "./format";
import { Icon } from "./icons";
import { CountUp } from "./CountUp";
import { IdleCard } from "./IdleCard";
import { Limits } from "./Limits";
import { Ring } from "./Ring";
import { StackedBars, type Bar } from "./StackedBars";
import { Timeline } from "./Timeline";
import { usePolled } from "./usePolled";
import { activeHours, averagePerDay, comparison, difference, sum } from "./week";

const FIRST_APPS = 8;

function AppList({ apps, background = [] }: { apps: AppUsage[]; background?: AppUsage[] }) {
  const behind = new Map(background.map((a) => [a.app_id, a.seconds]));
  const [all, setAll] = useState(false);
  const longest = apps[0]?.seconds ?? 1;
  return (
    <>
      <ol className="apps">
        {(all ? apps : apps.slice(0, FIRST_APPS)).map((a) => (
          <li key={a.app_id}>
            <AppIcon app={a} />
            <div className="app-name">
              <AppLink app={a} />
              <span className="muted">
                {a.category}
                {behind.has(a.app_id) && ` · +${duration(behind.get(a.app_id)!)} in background`}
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

const usedApps = (summary: Summary) => summary.apps.filter((a) => a.category !== IDLE);

/** The week at a glance: daily average against the week before, top app and total. */
function WeekTiles({ week, before }: { week: Summary; before: Summary }) {
  const now = Date.now() / 1000;
  const average = averagePerDay(week.buckets, now);
  const top = usedApps(week)[0];
  return (
    <div className="tiles">
      <Accent app={top}>
        <h2>
          <Icon name="average" /> Average per day
        </h2>
        <p className="hero">
          <CountUp key={week.from} seconds={average ?? 0} />
        </p>
        <p>{comparison(average, averagePerDay(before.buckets, now))}</p>
      </Accent>
      <section className="card">
        <h2>
          <Icon name="top" /> Most used app
        </h2>
        {top ? (
          <>
            {" "}
            <p className="figure with-icon">
              <AppIcon app={top} />
              <AppLink app={top} />
            </p>
            <p className="muted">
              <span className="swatch" style={{ background: colour(top.category) }} />{" "}
              {duration(top.seconds)}, {share(top.seconds, week.total)} of your time
            </p>
          </>
        ) : (
          <p className="figure">None yet</p>
        )}
      </section>
      <section className="card">
        <h2>
          <Icon name="total" /> Total, 7 days
        </h2>
        <p className="figure">{duration(week.total)}</p>
        <p className="muted">
          {before.total > 0
            ? `${duration(before.total)} the week before`
            : "Nothing the week before"}
        </p>
      </section>
    </div>
  );
}

/** The day at a glance: total against the day before, top app and longest stretch. */
function DayBanner({ day, today }: { day: Summary; today: boolean }) {
  const top = usedApps(day)[0];
  const than = today ? "yesterday by this time" : "the day before";
  return (
    <Accent app={top} className="banner">
      <div className="banner-total">
        <h2>
          <Icon name="Today" /> Total screen time
        </h2>
        <p className="hero">
          <CountUp key={day.from} seconds={day.total} />
        </p>
        <p>
          {day.day_before === null
            ? `Nothing recorded ${today ? "yesterday" : "the day before"}`
            : difference(day.total, day.day_before, than)}
        </p>
      </div>
      {top && (
        <>
          <div className="panel">
            <h2>
              <Icon name="top" /> Most used app
            </h2>
            <p className="figure with-icon">
              <AppIcon app={top} />
              <AppLink app={top} />
            </p>
            <p>
              {duration(top.seconds)}, {share(top.seconds, day.total)} of your time
            </p>
          </div>
          <div className="panel">
            <h2>
              <Icon name="total" /> Longest stretch
            </h2>
            <p className="figure">{duration(day.longest_stretch)}</p>
            <p>without a 5-minute break</p>
          </div>
        </>
      )}
    </Accent>
  );
}

/** The apps behind one bar, longest first. */
function appsIn(bucket: Bucket, apps: AppUsage[]): AppUsage[] {
  return apps
    .filter((a) => bucket.by_app[a.app_id] > 0)
    .map((a) => ({ ...a, seconds: bucket.by_app[a.app_id] }))
    .sort((a, b) => b.seconds - a.seconds);
}

/** The Dashboard page (seven days by date) and the Today page (one day by hour). */
export function Usage(props: {
  range: "day" | "week";
  /** The last day shown; null follows today, also past midnight. */
  end: string | null;
  setEnd: (end: string | null) => void;
  openDay: (date: string) => void;
}) {
  const { range, end, setEnd, openDay } = props;
  const { data: loaded, error } = usePolled(async () => {
    if (range === "day") {
      const [data, apps, categories] = await Promise.all([
        api.day(end),
        api.apps(),
        api.categoryLimits(),
      ]);
      return { data, before: null, limits: { apps, categories } };
    }
    const data = await api.week(end);
    return { data, before: await api.week(addDays(data.from, -1)), limits: null };
  }, end ?? "");
  const step = range === "day" ? 1 : 7;

  function move(days: number) {
    const today = isoDate(new Date());
    const to = addDays(end ?? today, days);
    setEnd(to >= today ? null : to);
  }

  if (!loaded) return <p className="muted">{error ? `Could not load: ${error}` : "Loading…"}</p>;
  const { data, before, limits } = loaded;

  const [first, last] = range === "day" ? activeHours(data.buckets) : [0, data.buckets.length];
  const bars: Bar[] = data.buckets.slice(first, last).map((b, i) => {
    const apps = appsIn(b, data.apps);
    if (range === "week") {
      const date = addDays(data.from, i);
      const day = dayLabel(date);
      const label = date === isoDate(new Date()) ? "Today" : day.slice(0, 3);
      return { label, detail: day.slice(4), title: day, values: b.by_category, apps };
    }
    const from = clock(b.start);
    return {
      label: last - first <= 12 || i % 3 === 0 ? from : "",
      title: `${from}–${clock(b.end)}`,
      values: b.by_category,
      apps,
    };
  });
  // One full day is its own average, and a line through its bar would say nothing.
  const finished = data.buckets.filter(
    (b) => b.end <= Date.now() / 1000 && sum(b.by_category) > 0,
  ).length;
  const average =
    range === "week" && finished > 1 ? averagePerDay(data.buckets, Date.now() / 1000) : null;
  const heading =
    range === "day"
      ? end === null
        ? "Today"
        : dayLabel(data.to)
      : `${dayLabel(data.from)} – ${dayLabel(data.to)}`;

  const period = range === "week" ? "7 days" : heading;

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
      {range === "day" && <DayBanner day={data} today={end === null} />}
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
              average={average}
              open={range === "week" ? (i) => openDay(addDays(data.from, i)) : undefined}
            />
          </section>
          <IdleCard summary={data} period={period} />
          {range === "day" && (
            <section className="card">
              <h2>Your day</h2>
              <Timeline
                segments={data.timeline}
                apps={data.apps}
                from={data.buckets[first].start}
                to={data.buckets[last - 1].end}
              />
            </section>
          )}
          <div className="columns">
            <div>
              {limits && <Limits day={data} {...limits} />}
              <Ring
                summary={data}
                period={range === "week" ? "in 7 days" : end === null ? "today" : `on ${heading}`}
              />
              {data.background.length > 0 && (
                <section className="card">
                  <h2>
                    Open in the background <span className="period">{period}</span>
                  </h2>
                  <p className="muted note">
                    Every app you use, while it was open but not in front. Not added to your total,
                    because several apps run at once.
                  </p>
                  <AppList apps={data.background} />
                </section>
              )}
            </div>
            <section className="card">
              <h2>
                Most used apps <span className="period">{period}</span>
              </h2>
              <AppList apps={usedApps(data)} background={data.background} />
            </section>
          </div>
        </>
      )}
    </>
  );
}
