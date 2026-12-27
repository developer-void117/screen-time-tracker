import { Accent } from "./Accent";
import { AppIcon } from "./AppIcon";
import { api } from "./api";
import { addDays, dayLabel, duration, IDLE } from "./format";
import { Icon } from "./icons";
import { StackedBars, type Bar } from "./StackedBars";
import { usePolled } from "./usePolled";

const two = (hour: number) => `${String(hour % 24).padStart(2, "0")}:00`;

/** Everything about one app over the last 30 days. */
export function AppPage(props: {
  appId: number;
  back: () => void;
  openDay: (date: string) => void;
}) {
  const { data, error } = usePolled(() => api.appDetails(props.appId), String(props.appId));
  const back = <button onClick={props.back}>‹ Back</button>;
  if (!data) {
    return (
      <>
        {back}
        <p className="muted">{error ? `Could not load: ${error}` : "Loading…"}</p>
      </>
    );
  }

  const { app, days, hours } = data;
  const idle = app.category === IDLE;
  const used = days.filter((s) => s > 0);
  // From the first day of use, but always at least a week.
  const first = Math.max(
    0,
    Math.min(
      days.findIndex((s) => s > 0),
      days.length - 7,
    ),
  );
  const dates = days.map((_, i) => addDays(data.from, i));
  const values = (seconds: number) => ({ [app.category]: seconds });
  const count = days.length - first;
  const byDay: Bar[] = days.slice(first).map((seconds, i) => {
    const day = dayLabel(dates[first + i]);
    const date = i % Math.ceil(count / 7) === 0 ? day.slice(4) : "";
    const week = count <= 7 ? { label: day.slice(0, 3), detail: day.slice(4) } : { label: date };
    return { ...week, title: day, values: values(seconds), apps: [] };
  });
  const byHour: Bar[] = hours.map((seconds, h) => ({
    label: h % 3 === 0 ? two(h) : "",
    title: `${two(h)}–${two(h + 1)}`,
    values: values(seconds),
    apps: [],
  }));

  return (
    <>
      <div className="heading">
        {back}
        <div className="with-icon">
          <AppIcon app={app} />
          <div>
            <h1>{app.name}</h1>
            <span className="muted">
              {idle ? "The screen was on, but no app was in use" : `${app.category} · ${app.exe}`}
              {app.limit_minutes !== null && ` · limit ${duration(app.limit_minutes * 60)} a day`}
              {app.hidden && " · hidden from your lists"}
            </span>
          </div>
        </div>
      </div>
      {error && <p className="problem">Could not refresh: {error}</p>}
      {used.length === 0 ? (
        <section className="card">
          <p>Not used in the last 30 days.</p>
        </section>
      ) : (
        <>
          <div className="tiles">
            <Accent app={app}>
              <h2>
                <Icon name="total" /> Last 30 days
              </h2>
              <p className="hero">{duration(app.seconds)}</p>
              <p>
                {idle ? "On" : "Used on"} {used.length} {used.length === 1 ? "day" : "days"}
              </p>
            </Accent>
            <section className="card">
              <h2>
                <Icon name="average" /> {idle ? "Per day" : "On a day you use it"}
              </h2>
              <p className="figure">{duration(app.seconds / used.length)}</p>
              <p className="muted">on average</p>
            </section>
            <section className="card">
              <h2>
                <Icon name="Today" /> {idle ? "Longest idle time" : "Longest session"}
              </h2>
              <p className="figure">{duration(data.longest_session)}</p>
              <p className="muted">{idle ? "in one go" : "without 5 minutes away from it"}</p>
            </section>
          </div>
          <section className="card">
            <h2>Time per day</h2>
            <StackedBars
              bars={byDay}
              name={`Time in ${app.name} per day`}
              unit="Day"
              showTotals={count <= 7}
              open={(i) => props.openDay(dates[first + i])}
            />
          </section>
          <section className="card">
            <h2>{idle ? "When you are idle" : "When you use it"}</h2>
            <p className="muted note">Time at each hour of the day, all days added up.</p>
            <StackedBars bars={byHour} name={`When you use ${app.name}`} unit="Time" />
          </section>
        </>
      )}
    </>
  );
}
