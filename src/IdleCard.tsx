import { AppIcon } from "./AppIcon";
import { AppLink } from "./AppLink";
import type { Summary } from "./api";
import { duration, IDLE, share } from "./format";

/** How much of the screen time was idle: the screen was on, but no app was used. */
export function IdleCard({ summary, period }: { summary: Summary; period: string }) {
  const idle = summary.apps.find((a) => a.category === IDLE);
  if (!idle) return null;
  const active = summary.total - idle.seconds;
  return (
    <section className="card idle">
      <div className="idle-time">
        <AppIcon app={idle} />
        <div>
          <h2>
            <AppLink app={idle} /> <span className="period">{period}</span>
          </h2>
          <p className="figure">{duration(idle.seconds)}</p>
        </div>
      </div>
      <div className="idle-split">
        <div className="split" aria-hidden="true">
          <span className="split-active" style={{ flexGrow: active }} />
          <span className="split-idle" style={{ flexGrow: idle.seconds }} />
        </div>
        <ul>
          <li>
            <span className="swatch split-active" />
            <span>Using apps</span>
            <b>{duration(active)}</b>
            <span className="muted">{share(active, summary.total)}</span>
          </li>
          <li>
            <span className="swatch split-idle" />
            <span>Idle</span>
            <b>{duration(idle.seconds)}</b>
            <span className="muted">{share(idle.seconds, summary.total)}</span>
          </li>
        </ul>
        <p className="muted note">
          The screen was on, but you were away or not using an app. Included in your total.
        </p>
      </div>
    </section>
  );
}
