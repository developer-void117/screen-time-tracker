import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { api, type Accent, type Theme } from "./api";
import { addDays, duration, isoDate } from "./format";
import { Updates } from "./Updates";
import { usePolled } from "./usePolled";

const BREAK_CHOICES = [30, 45, 60, 90, 120, 180, 240];

const THEMES: [Theme, string][] = [
  ["system", "Same as Windows"],
  ["light", "Light"],
  ["dark", "Dark"],
];

const ACCENTS: [Accent, string][] = [
  ["violet", "Violet"],
  ["blue", "Blue"],
  ["green", "Green"],
  ["pink", "Pink"],
];

export function SettingsPage({ onChange }: { onChange: () => void }) {
  const { data, error, reload } = usePolled(api.settings);
  const [message, setMessage] = useState<{ text: string; bad: boolean } | null>(null);
  const [idle, setIdle] = useState<string | null>(null);
  const [from, setFrom] = useState(() => addDays(isoDate(new Date()), -29));
  const [to, setTo] = useState(() => isoDate(new Date()));
  const [confirming, setConfirming] = useState(false);

  /** Runs a change, says how it went and shows the real state afterwards. */
  async function run(action: () => Promise<string | null>) {
    try {
      const text = await action();
      setMessage(text === null ? null : { text, bad: false });
    } catch (e) {
      setMessage({ text: `That did not work: ${e}`, bad: true });
    }
    await reload();
    onChange();
  }

  function saveIdle() {
    if (idle === null) return;
    const text = idle.trim();
    setIdle(null);
    if (text === String(data?.idle_minutes)) return;
    void run(async () => {
      const minutes = Number(text);
      if (!Number.isInteger(minutes) || minutes < 1 || minutes > 60) {
        throw "choose between 1 and 60 minutes";
      }
      await api.setIdleMinutes(minutes);
      return `You now count as away after ${minutes} min without input.`;
    });
  }

  async function exportCsv() {
    const path = await save({
      defaultPath: `screen-time-${from}-to-${to}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (path === null) return null;
    const rows = await api.exportCsv(path, from, to);
    return `Saved ${rows} ${rows === 1 ? "session" : "sessions"} to ${path}`;
  }

  if (!data) return <p className="muted">{error ? `Could not load: ${error}` : "Loading…"}</p>;

  return (
    <>
      <h1>Settings</h1>
      <div role="status">
        {(message || error) && (
          <p className={message && !message.bad ? "message" : "problem"}>
            {message?.text ?? error}
          </p>
        )}
      </div>
      <section className="card">
        <h2>Appearance</h2>
        <fieldset className="setting">
          <legend>Light or dark</legend>
          <span className="choices">
            {THEMES.map(([theme, label]) => (
              <label key={theme}>
                <input
                  type="radio"
                  name="theme"
                  checked={data.theme === theme}
                  onChange={() =>
                    void run(async () => {
                      await api.setTheme(theme);
                      return null;
                    })
                  }
                />
                {label}
              </label>
            ))}
          </span>
        </fieldset>
        <fieldset className="setting">
          <legend>Highlight colour</legend>
          <span className="choices">
            {ACCENTS.map(([accent, label]) => (
              <label key={accent}>
                <input
                  type="radio"
                  name="accent"
                  checked={data.accent === accent}
                  onChange={() =>
                    void run(async () => {
                      await api.setAccent(accent);
                      document.documentElement.dataset.accent = accent;
                      return null;
                    })
                  }
                />
                <span className="swatch accent-swatch" data-accent={accent} />
                {label}
              </label>
            ))}
          </span>
        </fieldset>
      </section>
      <section className="card">
        <h2>Tracking</h2>
        <label className="setting">
          <span>
            Count me as away after
            <span className="muted">
              Minutes without keyboard, mouse or controller. Fullscreen games and videos always
              count.
            </span>
          </span>
          <span className="limit">
            <input
              inputMode="numeric"
              value={idle ?? data.idle_minutes}
              onChange={(e) => setIdle(e.target.value)}
              onBlur={saveIdle}
              onKeyDown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
              }}
            />
            <span className="muted">min</span>
          </span>
        </label>
        <label className="setting">
          <span>
            Start with Windows
            <span className="muted">Starts quietly next to the clock, without this window.</span>
          </span>
          <input
            type="checkbox"
            checked={data.autostart}
            onChange={(e) => {
              const enabled = e.target.checked;
              void run(async () => {
                await api.setAutostart(enabled);
                return null;
              });
            }}
          />
        </label>
        <div className="setting">
          <span>
            {data.paused ? "Tracking is paused" : "Tracking is on"}
            <span className="muted">While paused, nothing is recorded.</span>
          </span>
          <button
            onClick={() =>
              void run(async () => {
                await api.setPaused(!data.paused);
                return null;
              })
            }
          >
            {data.paused ? "Resume tracking" : "Pause tracking"}
          </button>
        </div>
      </section>
      <section className="card">
        <h2>Notifications</h2>
        <label className="setting">
          <span>
            Remind me to take a break
            <span className="muted">
              After this long at the screen. Being away for 5 minutes counts as a break.
            </span>
          </span>
          <select
            value={data.break_minutes}
            onChange={(e) => {
              const minutes = Number(e.target.value);
              void run(async () => {
                await api.setBreakMinutes(minutes);
                return null;
              });
            }}
          >
            <option value={0}>Never</option>
            {BREAK_CHOICES.map((m) => (
              <option key={m} value={m}>
                {duration(m * 60)}
              </option>
            ))}
          </select>
        </label>
        <label className="setting">
          <span>
            Weekly summary
            <span className="muted">
              Your total and most used app of last week, when you first use the PC in a new week.
            </span>
          </span>
          <input
            type="checkbox"
            checked={data.weekly_summary}
            onChange={(e) => {
              const enabled = e.target.checked;
              void run(async () => {
                await api.setWeeklySummary(enabled);
                return null;
              });
            }}
          />
        </label>
      </section>
      <section className="card">
        <h2>Your data</h2>
        <p className="muted">
          Only app names, file locations and times are saved, and only on this PC. Window titles,
          keys and screen contents are never read. History older than 2 months is deleted
          automatically; export it first if you want to keep it.
        </p>
        <div className="setting">
          <span className="dates">
            <label>
              From{" "}
              <input type="date" value={from} max={to} onChange={(e) => setFrom(e.target.value)} />
            </label>
            <label>
              to <input type="date" value={to} min={from} onChange={(e) => setTo(e.target.value)} />
            </label>
          </span>
          <button disabled={!from || !to || from > to} onClick={() => void run(exportCsv)}>
            Export as spreadsheet (CSV)
          </button>
        </div>
        <div className="setting">
          <span>
            Clear history
            <span className="muted">
              Deletes all recorded time, and the category and limit you chose for each app.
            </span>
          </span>
          {confirming ? (
            <span className="nav-buttons">
              <button
                className="danger"
                onClick={() => {
                  setConfirming(false);
                  void run(async () => {
                    await api.clearHistory();
                    return "History cleared.";
                  });
                }}
              >
                Yes, delete everything
              </button>
              <button autoFocus onClick={() => setConfirming(false)}>
                Cancel
              </button>
            </span>
          ) : (
            <button onClick={() => setConfirming(true)}>Clear history…</button>
          )}
        </div>
      </section>
      <Updates version={data.version} />
    </>
  );
}
