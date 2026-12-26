import { useState, type KeyboardEvent, type PointerEvent } from "react";
import { AppIcon } from "./AppIcon";
import type { AppUsage, Segment } from "./api";
import { clock, colour, duration } from "./format";

/** Pointing this close to a segment (share of the width) also finds it. */
const NEAR = 0.006;
/** Segments at least this wide (share of the width) show their app's icon. */
const ROOM_FOR_ICON = 0.045;

/** Which app was in front when, as one strip from `from` to `to`. */
export function Timeline(props: {
  segments: Segment[];
  apps: AppUsage[];
  from: number;
  to: number;
}) {
  const { from, to } = props;
  const [active, setActive] = useState<number | null>(null);
  const apps = new Map(props.apps.map((a) => [a.app_id, a]));
  const parts = props.segments.flatMap((s) => {
    const app = apps.get(s.app_id);
    return app ? [{ ...s, app }] : [];
  });
  const at = (time: number) => (time - from) / (to - from);
  const percent = (part: number) => `${100 * part}%`;

  function onPointerMove(e: PointerEvent) {
    const box = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - box.left) / box.width;
    let best: number | null = null;
    let distance = NEAR;
    parts.forEach((p, i) => {
      const d = Math.max(at(p.start) - x, x - at(p.end), 0);
      if (d < distance) [best, distance] = [i, d];
    });
    setActive(best);
  }

  function onKeyDown(e: KeyboardEvent) {
    const last = parts.length - 1;
    const next = {
      ArrowRight: Math.min(last, (active ?? -1) + 1),
      ArrowLeft: Math.max(0, (active ?? last + 1) - 1),
      Home: 0,
      End: last,
      Escape: null,
    }[e.key];
    if (next === undefined) return;
    e.preventDefault();
    setActive(next);
  }

  const hours = Math.round((to - from) / 3600);
  const every = hours <= 12 ? 1 : 3;
  const labels = Array.from({ length: hours }, (_, i) => i).filter((i) => i % every === 0);
  const shown = active === null ? undefined : parts[active];
  const centre = shown ? at((shown.start + shown.end) / 2) : 0;
  const times = (s: Segment) => `${clock(s.start)}–${clock(s.end)}`;

  return (
    <div className="timeline">
      <div
        className="strip"
        role="img"
        aria-label="Which app you used when. Use the left and right arrow keys to read each part."
        tabIndex={0}
        onPointerMove={onPointerMove}
        onPointerLeave={() => setActive(null)}
        onKeyDown={onKeyDown}
        onBlur={() => setActive(null)}
      >
        {parts.map((p, i) => (
          <div
            key={p.start}
            className={i === active ? "segment active" : "segment"}
            style={{
              left: percent(at(p.start)),
              width: percent(at(p.end) - at(p.start)),
              background: colour(p.app.category),
            }}
          >
            {at(p.end) - at(p.start) >= ROOM_FOR_ICON && (
              <span className="chip">
                <AppIcon app={p.app} />
              </span>
            )}
          </div>
        ))}
      </div>
      {shown && (
        <div
          className="tooltip"
          role="status"
          style={
            centre < 0.5
              ? { left: `calc(${percent(centre)} + 12px)` }
              : { right: `calc(${percent(1 - centre)} + 12px)` }
          }
        >
          <div className="tooltip-title">{times(shown)}</div>
          <div className="tooltip-app">
            <AppIcon app={shown.app} />
            <b>{shown.app.name}</b>
          </div>
          <div className="tooltip-row">{duration(shown.end - shown.start)}</div>
        </div>
      )}
      <div className="hours" aria-hidden="true">
        {labels.map((i) => (
          <span key={i} style={{ left: percent(i / hours) }}>
            {clock(from + i * 3600)}
          </span>
        ))}
      </div>
      <details>
        <summary>Show as a table</summary>
        <div className="scroll tall">
          <table>
            <thead>
              <tr>
                <th>Time</th>
                <th>App</th>
                <th className="number">For</th>
              </tr>
            </thead>
            <tbody>
              {parts.map((p) => (
                <tr key={p.start}>
                  <td>{times(p)}</td>
                  <td>{p.app.name}</td>
                  <td className="number">{duration(p.end - p.start)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}
