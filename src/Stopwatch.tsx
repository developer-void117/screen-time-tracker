const RING = 78;
const AROUND = 2 * Math.PI * RING;

/**
 * A stopwatch: the hand goes round once a minute and the ring empties as time runs out.
 * `elapsed` is in whole seconds. It only moves when that changes, once a second.
 */
export function Stopwatch(props: { elapsed: number; total: number; running: boolean }) {
  const { elapsed, total, running } = props;
  const left = Math.max(0, 1 - elapsed / total);
  return (
    <svg
      className={running ? "stopwatch running" : "stopwatch"}
      viewBox="0 0 200 224"
      aria-hidden="true"
    >
      <g className="pusher">
        <rect x="90" y="2" width="20" height="12" rx="4" />
        <rect x="95" y="12" width="10" height="14" />
      </g>
      <rect x="93" y="12" width="14" height="14" rx="3" transform="rotate(42 100 124)" />
      <circle className="case" cx="100" cy="124" r="94" />
      <circle className="ring-back" cx="100" cy="124" r={RING} />
      <circle
        className="ring-left"
        cx="100"
        cy="124"
        r={RING}
        strokeDasharray={`${left * AROUND} ${AROUND}`}
        transform="rotate(-90 100 124)"
      />
      {Array.from({ length: 60 }, (_, i) => (
        <line
          key={i}
          className={i % 5 === 0 ? "mark five" : "mark"}
          x1="100"
          x2="100"
          y1={i % 5 === 0 ? 60 : 62}
          y2={i % 5 === 0 ? 70 : 66}
          transform={`rotate(${i * 6} 100 124)`}
        />
      ))}
      {[60, 15, 30, 45].map((n, i) => (
        <text key={n} x={100 + [0, 41, 0, -41][i]} y={124 + [-39, 0, 41, 0][i]}>
          {n}
        </text>
      ))}
      {/* Counts on past 360 degrees, so the hand never swings back. */}
      <g className="hand" style={{ transform: `rotate(${elapsed * 6}deg)` }}>
        <line x1="100" y1="144" x2="100" y2="64" />
      </g>
      <circle className="hub" cx="100" cy="124" r="7" />
    </svg>
  );
}
