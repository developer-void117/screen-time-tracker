import { useEffect, useState } from "react";
import { duration } from "./format";

const MS = 600;

/** A duration that counts up once when it appears, unless Windows has animations turned off. */
export function CountUp({ seconds }: { seconds: number }) {
  const [part, setPart] = useState(() =>
    matchMedia("(prefers-reduced-motion: reduce)").matches ? 1 : 0,
  );
  useEffect(() => {
    let frame = 0;
    const begin = performance.now();
    const step = (now: number) => {
      const t = Math.min(1, Math.max(0, now - begin) / MS);
      setPart((shown) => Math.max(shown, 1 - (1 - t) ** 3));
      if (t < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    // A window that is not being drawn gets no frames, and must still show the right number.
    const done = setTimeout(() => setPart(1), MS + 100);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(done);
    };
  }, []);
  return <>{duration(part < 1 ? seconds * part : seconds)}</>;
}
