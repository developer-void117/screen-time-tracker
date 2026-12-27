import { useEffect, useState } from "react";
import { AppIcon } from "./AppIcon";
import { AppLink } from "./AppLink";
import { api, type AppUsage } from "./api";
import { CATEGORIES, colour, duration, IDLE, parseLimit, SHOWN } from "./format";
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

const SORTS = {
  "Most used": (a: AppUsage, b: AppUsage) => b.seconds - a.seconds || byName(a, b),
  Name: byName,
  Category: (a: AppUsage, b: AppUsage) =>
    order(a.category) - order(b.category) || b.seconds - a.seconds || byName(a, b),
};
type Sort = keyof typeof SORTS;

function byName(a: AppUsage, b: AppUsage): number {
  return a.name.localeCompare(b.name);
}
function order(category: string): number {
  return (SHOWN as readonly string[]).indexOf(category);
}

export function Apps() {
  const apps = usePolled(api.apps);
  const limits = usePolled(api.categoryLimits);
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("Most used");
  const [problem, setProblem] = useState<string | null>(null);

  async function change(action: Promise<void>) {
    try {
      await action;
      setProblem(null);
    } catch (e) {
      setProblem(String(e));
    }
    await apps.reload();
  }

  const error = problem ?? apps.error ?? limits.error;
  const wanted = search.trim().toLowerCase();
  const found = apps.data
    ?.filter((a) => `${a.name} ${a.exe}`.toLowerCase().includes(wanted))
    .sort(SORTS[sort]);
  const shown = found?.filter((a) => !a.hidden);
  const hidden = apps.data?.filter((a) => a.hidden).sort(byName) ?? [];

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
          <div className="tools">
            <label>
              <span className="muted">Sort by</span>{" "}
              <select value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
                {Object.keys(SORTS).map((s) => (
                  <option key={s}>{s}</option>
                ))}
              </select>
            </label>
            <input
              type="search"
              placeholder="Search apps"
              aria-label="Search apps"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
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
                  <th aria-label="Hide" />
                </tr>
              </thead>
              <tbody>
                {shown?.map((a) => (
                  <tr key={a.app_id}>
                    <td>
                      <div className="with-icon">
                        <AppIcon app={a} />
                        <div>
                          <AppLink app={a} />
                          <span className="muted exe">{a.exe || "Screen on, no app in use"}</span>
                        </div>
                      </div>
                    </td>
                    <td className="number">{duration(a.seconds)}</td>
                    <td className="category">
                      <span className="swatch" style={{ background: colour(a.category) }} />
                      {a.category === IDLE ? (
                        IDLE
                      ) : (
                        <select
                          aria-label={`Category of ${a.name}`}
                          value={a.category}
                          onChange={(e) =>
                            void change(api.setAppCategory(a.app_id, e.target.value))
                          }
                        >
                          {CATEGORIES.map((c) => (
                            <option key={c}>{c}</option>
                          ))}
                        </select>
                      )}
                    </td>
                    <td>
                      {a.category !== IDLE && (
                        <LimitInput
                          value={a.limit_minutes}
                          label={`Daily limit for ${a.name}`}
                          save={async (minutes) => {
                            await api.setAppLimit(a.app_id, minutes);
                            await apps.reload();
                          }}
                        />
                      )}
                    </td>
                    <td>
                      <button
                        aria-label={`Hide ${a.name}`}
                        onClick={() => void change(api.setAppHidden(a.app_id, true))}
                      >
                        Hide
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      {hidden.length > 0 && (
        <section className="card">
          <h2>Hidden apps</h2>
          <p className="muted note">
            Left out of your lists, charts, totals and exports, and you get no reminder for their
            limits. They are still recorded, so nothing is lost when you show them again.
          </p>
          <ul className="hidden-apps">
            {hidden.map((a) => (
              <li key={a.app_id}>
                <AppIcon app={a} />
                <AppLink app={a} />
                <button
                  aria-label={`Show ${a.name} again`}
                  onClick={() => void change(api.setAppHidden(a.app_id, false))}
                >
                  Show again
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
