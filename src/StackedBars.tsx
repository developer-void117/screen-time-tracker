import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { AppIcon } from "./AppIcon";
import type { AppUsage, ByCategory } from "./api";
import { axisTicks, CATEGORIES, colour, duration } from "./format";
import { sum } from "./week";

export interface Bar {
  /** Under the bar; empty to leave it out. */
  label: string;
  /** Names the bar in the tooltip and the table. */
  title: string;
  values: ByCategory;
  /** Apps used in this bar, longest first. */
  apps: AppUsage[];
}

const HEIGHT = 240;
const TOP = 22;
const BOTTOM = 24;
const LEFT = 76;
const GAP = 2;
const TOOLTIP_APPS = 4;

/** Square at the bottom, rounded at the top. */
function roundedTop(x: number, y: number, w: number, h: number): string {
  const r = Math.min(4, h, w / 2);
  return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
}

/** Time per category in each bar, with a tooltip, a legend and the same data as a table. */
export function StackedBars(props: {
  bars: Bar[];
  name: string;
  /** Column heading of the bars in the table: "Hour", "Day". */
  unit: string;
  showTotals?: boolean;
  /** Called with the bar that was clicked; without it bars do nothing. */
  open?: (bar: number) => void;
}) {
  const { bars, name, unit, showTotals, open } = props;
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const [active, setActive] = useState<number | null>(null);

  useEffect(() => {
    if (!box.current) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(box.current);
    return () => observer.disconnect();
  }, []);

  const used = CATEGORIES.filter((c) => bars.some((b) => (b.values[c] ?? 0) > 0));
  const longest = Math.max(0, ...bars.map((b) => sum(b.values)));
  // Totals above the bars need room below the top line.
  const ticks = axisTicks(showTotals ? longest * 1.12 : longest);
  const top = ticks[ticks.length - 1];
  const plot = HEIGHT - TOP - BOTTOM;
  const y = (seconds: number) => TOP + plot * (1 - seconds / top);
  const band = Math.max(0, width - LEFT) / Math.max(1, bars.length);
  const barWidth = Math.min(44, band * 0.62);

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Enter" && open && active !== null) return open(active);
    const last = bars.length - 1;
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

  const shown = active === null ? undefined : bars[active];
  const centre = LEFT + band * ((active ?? 0) + 0.5);

  return (
    <figure className="chart">
      {used.length > 1 && (
        <ul className="legend">
          {used.map((c) => (
            <li key={c}>
              <span className="swatch" style={{ background: colour(c) }} />
              {c}
            </li>
          ))}
        </ul>
      )}
      <div className="plot" ref={box} onPointerLeave={() => setActive(null)}>
        <svg
          width={width}
          height={HEIGHT}
          role="img"
          aria-label={`${name}. Use the left and right arrow keys to read each bar${open ? " and Enter to open it" : ""}.`}
          tabIndex={0}
          onKeyDown={onKeyDown}
          onBlur={() => setActive(null)}
        >
          {ticks.map((t) => (
            <g key={t}>
              <line className="grid" x1={LEFT} x2={width} y1={y(t)} y2={y(t)} />
              <text className="axis" x={LEFT - 8} y={y(t) + 4} textAnchor="end">
                {duration(t)}
              </text>
            </g>
          ))}
          {bars.map((bar, i) => {
            const x = LEFT + band * i + (band - barWidth) / 2;
            const parts = used.filter((c) => (bar.values[c] ?? 0) > 0);
            const total = sum(bar.values);
            let below = 0;
            return (
              <g key={bar.title} className={active === i ? "bar active" : "bar"}>
                {showTotals && <path className="slot" d={roundedTop(x, TOP, barWidth, plot)} />}
                <g className="grow-up">
                  {parts.map((c, n) => {
                    const from = y(below);
                    below += bar.values[c];
                    const to = y(below);
                    // Leave a gap above the segment below, but never hide a small segment.
                    const height = Math.max(1, from - to - (n > 0 ? GAP : 0));
                    return n === parts.length - 1 ? (
                      <path key={c} d={roundedTop(x, to, barWidth, height)} fill={colour(c)} />
                    ) : (
                      <rect
                        key={c}
                        x={x}
                        y={to}
                        width={barWidth}
                        height={height}
                        fill={colour(c)}
                      />
                    );
                  })}
                </g>
                {showTotals && total > 0 && (
                  <text className="cap" x={x + barWidth / 2} y={y(total) - 6} textAnchor="middle">
                    {duration(total)}
                  </text>
                )}
                <text className="axis" x={x + barWidth / 2} y={HEIGHT - 6} textAnchor="middle">
                  {bar.label}
                </text>
                <rect
                  className={open ? "hit opens" : "hit"}
                  x={LEFT + band * i}
                  y={0}
                  width={band}
                  height={HEIGHT}
                  onPointerEnter={() => setActive(i)}
                  onClick={open && (() => open(i))}
                />
              </g>
            );
          })}
        </svg>
        {shown && (
          <div
            className="tooltip"
            role="status"
            style={centre < width / 2 ? { left: centre + 16 } : { right: width - centre + 16 }}
          >
            <div className="tooltip-title">{shown.title}</div>
            <strong>{duration(sum(shown.values))}</strong>
            {used
              .filter((c) => (shown.values[c] ?? 0) > 0)
              .map((c) => (
                <div key={c} className="tooltip-row">
                  <span className="key" style={{ background: colour(c) }} />
                  <b>{duration(shown.values[c])}</b> {c}
                </div>
              ))}
            {shown.apps.length > 0 && (
              <ul className="tooltip-apps">
                {shown.apps.slice(0, TOOLTIP_APPS).map((a) => (
                  <li key={a.app_id}>
                    <AppIcon app={a} />
                    <span>{a.name}</span>
                    <b>{duration(a.seconds)}</b>
                  </li>
                ))}
              </ul>
            )}
            {shown.apps.length > TOOLTIP_APPS && (
              <div className="tooltip-row">and {shown.apps.length - TOOLTIP_APPS} more</div>
            )}
            {open && <div className="tooltip-hint">Click to open this day</div>}
          </div>
        )}
      </div>
      <details>
        <summary>Show as a table</summary>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>{unit}</th>
                {used.map((c) => (
                  <th key={c} className="number">
                    {c}
                  </th>
                ))}
                <th className="number">Total</th>
              </tr>
            </thead>
            <tbody>
              {bars
                .filter((b) => sum(b.values) > 0)
                .map((b) => (
                  <tr key={b.title}>
                    <td>{b.title}</td>
                    {used.map((c) => (
                      <td key={c} className="number">
                        {b.values[c] ? duration(b.values[c]) : "–"}
                      </td>
                    ))}
                    <td className="number">{duration(sum(b.values))}</td>
                  </tr>
                ))}
            </tbody>
          </table>
        </div>
      </details>
    </figure>
  );
}
