import { useEffect, useState } from "react";
import { AppIcon } from "./AppIcon";
import { api } from "./api";
import { CATEGORIES, duration, parseLimit } from "./format";
import { colour } from "./StackedBars";
import { usePolled } from "./usePolled";

/** A daily limit in minutes, saved on Enter or when leaving the field. */
function LimitInput(props: {
  value: number | null;
  label: string;
  save: (minutes: number | null) => Promise<void>;
}) {
  const saved = props.value === null ? "" : String(props.value);
  const [text, setText] = useState(saved);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => setText(saved), [saved]);

  async function commit() {
    if (text.trim() === saved) return setProblem(null);
    const minutes = parseLimit(text);
    if (minutes === undefined) return setProblem("Enter 1 to 1440 minutes");
    try {
      await props.save(minutes);
      setProblem(null);
    } catch (e) {
      setProblem(String(e));
    }
  }

  return (
    <span className="limit">
      <input
        inputMode="numeric"
        placeholder="None"
        aria-label={props.label}
        aria-invalid={problem !== null}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => void commit()}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
      <span className="muted">min</span>
      {problem && (
        <span className="problem" role="alert">
          {problem}
        </span>
      )}
    </span>
  );
}

export function Apps() {
  const apps = usePolled(api.apps);
  const limits = usePolled(api.categoryLimits);
  const [search, setSearch] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  async function setCategory(appId: number, category: string) {
    try {
      await api.setAppCategory(appId, category);
      setProblem(null);
    } catch (e) {
      setProblem(String(e));
    }
    await apps.reload();
  }

  const error = problem ?? apps.error ?? limits.error;
  const wanted = search.trim().toLowerCase();
  const shown = apps.data?.filter((a) => `${a.name} ${a.exe}`.toLowerCase().includes(wanted));

  return (
    <>
      <h1>Apps</h1>
      <p className="muted">
        A limit is in minutes per day. You get one notification when you reach it; nothing is
        blocked.
      </p>
      {error && <p className="problem">Something went wrong: {error}</p>}
      <section className="card">
        <h2>Category limits</h2>
        <div className="category-limits">
          {limits.data &&
            CATEGORIES.map((c) => (
              <div key={c}>
                <span>
                  <span className="swatch" style={{ background: colour(c) }} /> {c}
                </span>
                <LimitInput
                  value={limits.data?.[c] ?? null}
                  label={`Daily limit for ${c}`}
                  save={async (minutes) => {
                    await api.setCategoryLimit(c, minutes);
                    await limits.reload();
                  }}
                />
              </div>
            ))}
        </div>
      </section>
      <section className="card">
        <div className="heading">
          <h2>All apps</h2>
          <input
            type="search"
            placeholder="Search apps"
            aria-label="Search apps"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        {shown?.length === 0 ? (
          <p className="muted">{wanted ? "No app matches." : "No apps recorded yet."}</p>
        ) : (
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>App</th>
                  <th className="number">Last 7 days</th>
                  <th>Category</th>
                  <th>Daily limit</th>
                </tr>
              </thead>
              <tbody>
                {shown?.map((a) => (
                  <tr key={a.app_id}>
                    <td>
                      <div className="with-icon">
                        <AppIcon app={a} />
                        <div>
                          {a.name}
                          <span className="muted exe">{a.exe}</span>
                        </div>
                      </div>
                    </td>
                    <td className="number">{duration(a.seconds)}</td>
                    <td className="category">
                      <span className="swatch" style={{ background: colour(a.category) }} />
                      <select
                        aria-label={`Category of ${a.name}`}
                        value={a.category}
                        onChange={(e) => void setCategory(a.app_id, e.target.value)}
                      >
                        {CATEGORIES.map((c) => (
                          <option key={c}>{c}</option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <LimitInput
                        value={a.limit_minutes}
                        label={`Daily limit for ${a.name}`}
                        save={async (minutes) => {
                          await api.setAppLimit(a.app_id, minutes);
                          await apps.reload();
                        }}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );
}
