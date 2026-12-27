import { useEffect, useState } from "react";
import { api, type FocusSession, type FocusTarget } from "./api";
import { CATEGORIES, clock, dayLabel, duration, isoDate, share } from "./format";
import { countdown, parseMinutes, running } from "./focus";
import { Icon } from "./icons";
import { Stopwatch } from "./Stopwatch";
import { usePolled } from "./usePolled";

const LENGTHS = ["25", "50"];

/** The time now in whole seconds, right when each one starts. */
function useNow(): number {
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  useEffect(() => {
    const timer = setTimeout(
      () => setNow(Math.floor(Date.now() / 1000)),
      1010 - (Date.now() % 1000),
    );
    return () => clearTimeout(timer);
  });
  return now;
}

/** How much of a session went to what it was for, and where the rest went. */
function Split({ session }: { session: FocusSession }) {
  const { name, on_target, total, elsewhere } = session;
  if (total === 0) return <p className="muted">No time recorded yet.</p>;
  return (
    <>
      <div className="split" aria-hidden="true">
        {on_target > 0 && <span className="split-active" style={{ flexGrow: on_target }} />}
        {total > on_target && (
          <span className="split-idle" style={{ flexGrow: total - on_target }} />
        )}
      </div>
      <p className="focus-split">
        <span>
          <span className="swatch split-active" /> {name} <b>{duration(on_target)}</b>{" "}
          <span className="muted">{share(on_target, total)}</span>
        </span>
        <span>
          <span className="swatch split-idle" /> Everything else{" "}
          <b>{duration(total - on_target)}</b>
        </span>
      </p>
      {elsewhere.length > 0 && (
        <p className="muted note">
          {elsewhere
            .slice(0, 3)
            .map((a) => `${a.name} ${duration(a.seconds)}`)
            .join(" · ")}
        </p>
      )}
    </>
  );
}

/** The countdown of the session that runs now. */
function Running(props: { session: FocusSession; ended: () => void; stop: () => void }) {
  const { session, ended, stop } = props;
  const now = useNow();
  const left = session.end - now;
  const over = left <= 0;
  useEffect(() => {
    if (over) ended();
  }, [over]);
  return (
    <>
      <section className="card accent focus-now">
        <Stopwatch
          elapsed={Math.max(0, now - session.start)}
          total={session.end - session.start}
          running
        />
        <div>
          <h2>
            <Icon name="Focus" /> Focus on {session.name}
          </h2>
          <p className="hero" role="timer">
            {countdown(left)}
          </p>
          <p>
            Until {clock(session.end)}. You can close this window; you get a notification at the
            end.
          </p>
          <button onClick={stop}>Stop</button>
        </div>
      </section>
      <section className="card">
        <h2>So far</h2>
        <Split session={session} />
      </section>
    </>
  );
}

function NewSession({ start }: { start: (minutes: number, target: FocusTarget) => void }) {
  const { data: apps } = usePolled(api.apps);
  const [length, setLength] = useState("25");
  const [own, setOwn] = useState("");
  const [target, setTarget] = useState("Work");
  const minutes = parseMinutes(length === "own" ? own : length);

  return (
    <form
      className="card focus-new"
      onSubmit={(e) => {
        e.preventDefault();
        if (minutes === undefined) return;
        const id = Number(target);
        start(
          minutes,
          id > 0 ? { category: null, app_id: id } : { category: target, app_id: null },
        );
      }}
    >
      <Stopwatch elapsed={0} total={1} running={false} />
      <div>
        <h2>New focus session</h2>
        <fieldset className="setting">
          <legend>How long</legend>
          <span className="choices">
            {[...LENGTHS, "own"].map((l) => (
              <label key={l}>
                <input
                  type="radio"
                  name="length"
                  checked={length === l}
                  onChange={() => setLength(l)}
                />
                {l === "own" ? "Other" : `${l} min`}
              </label>
            ))}
          </span>
        </fieldset>
        {length === "own" && (
          <label className="setting">
            <span>
              Minutes
              <span className="muted">From 1 to 240</span>
            </span>
            <span className="limit">
              <input
                autoFocus
                inputMode="numeric"
                value={own}
                aria-invalid={own !== "" && minutes === undefined}
                onChange={(e) => setOwn(e.target.value)}
              />
              <span className="muted">min</span>
            </span>
          </label>
        )}
        <label className="setting">
          <span>
            Focus on
            <span className="muted">Time in anything else is shown apart. Nothing is blocked.</span>
          </span>
          <select value={target} onChange={(e) => setTarget(e.target.value)}>
            <optgroup label="Everything in a category">
              {CATEGORIES.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </optgroup>
            <optgroup label="One app">
              {(apps ?? [])
                .filter((a) => a.exe !== "" && !a.hidden)
                .map((a) => (
                  <option key={a.app_id} value={a.app_id}>
                    {a.name}
                  </option>
                ))}
            </optgroup>
          </select>
        </label>
        <button className="start" disabled={minutes === undefined}>
          Start
        </button>
      </div>
    </form>
  );
}

function when(start: number): string {
  const day = isoDate(new Date(start * 1000));
  return `${day === isoDate(new Date()) ? "Today" : dayLabel(day)}, ${clock(start)}`;
}

/** Set time aside for something, and see how much of it really went there. */
export function FocusPage() {
  const { data, error, reload } = usePolled(api.focusSessions);
  const [problem, setProblem] = useState<string | null>(null);

  async function run(action: Promise<void>) {
    try {
      await action;
      setProblem(null);
    } catch (e) {
      setProblem(`That did not work: ${e}`);
    }
    await reload();
  }

  if (!data) return <p className="muted">{error ? `Could not load: ${error}` : "Loading…"}</p>;
  const current = running(data, Date.now() / 1000);
  const past = current ? data.slice(1) : data;

  return (
    <>
      <h1>Focus</h1>
      {(problem ?? error) && <p className="problem">{problem ?? error}</p>}
      {current ? (
        <Running
          key={current.id}
          session={current}
          ended={() => void reload()}
          stop={() => void run(api.stopFocus())}
        />
      ) : (
        <NewSession start={(minutes, target) => void run(api.startFocus(minutes, target))} />
      )}
      {past.length > 0 && (
        <section className="card">
          <h2>Earlier sessions</h2>
          <ul className="focus-list">
            {past.map((s) => (
              <li key={s.id}>
                <div className="focus-title">
                  <span>{when(s.start)}</span>
                  <span className="muted">{duration(s.end - s.start)}</span>
                </div>
                <Split session={s} />
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
