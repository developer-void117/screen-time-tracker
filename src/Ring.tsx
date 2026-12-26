import { useState } from "react";
import type { Summary } from "./api";
import { CATEGORIES, colour, duration, share } from "./format";

const SIZE = 184;
const THICK = 22;
const RADIUS = (SIZE - THICK) / 2;
const AROUND = 2 * Math.PI * RADIUS;
const GAP = 3;

/** Each category's share of the time, as a ring around the total and in words. */
export function Ring({ summary, period }: { summary: Summary; period: string }) {
  const [active, setActive] = useState<string | null>(null);
  const used = CATEGORIES.filter((c) => (summary.by_category[c] ?? 0) > 0);
  const shown = active !== null && used.some((c) => c === active) ? active : null;
  const gap = used.length > 1 ? GAP : 0;
  let before = 0;
  return (
    <section className="card">
      <h2>Where your time went</h2>
      <div className="ring-row" onPointerLeave={() => setActive(null)}>
        <div className="ring">
          <svg width={SIZE} height={SIZE} viewBox={`0 0 ${SIZE} ${SIZE}`} aria-hidden="true">
            {used.map((c) => {
              const length = (AROUND * summary.by_category[c]) / summary.total;
              const start = before;
              before += length;
              return (
                <circle
                  key={c}
                  className={shown !== null && shown !== c ? "arc faded" : "arc"}
                  cx={SIZE / 2}
                  cy={SIZE / 2}
                  r={RADIUS}
                  stroke={colour(c)}
                  strokeWidth={THICK}
                  strokeDasharray={`${Math.max(1.5, length - gap)} ${AROUND}`}
                  strokeDashoffset={-start}
                  onPointerEnter={() => setActive(c)}
                />
              );
            })}
          </svg>
          <div className="ring-centre">
            <b>{duration(shown === null ? summary.total : summary.by_category[shown])}</b>
            <span className="muted">{shown ?? period}</span>
          </div>
        </div>
        <ul className="shares">
          {used.map((c) => (
            <li
              key={c}
              className={shown === c ? "active" : undefined}
              onPointerEnter={() => setActive(c)}
            >
              <span className="swatch" style={{ background: colour(c) }} />
              <span>{c}</span>
              <span className="muted">{share(summary.by_category[c], summary.total)}</span>
              <b>{duration(summary.by_category[c])}</b>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
