import { useCallback, useEffect, useRef, useState } from "react";

const EVERY_MS = 10_000;

/** Loads data now, every 10 s while the window is visible, and whenever `key` changes. */
export function usePolled<T>(load: () => Promise<T>, key: string = "") {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef(load);
  latest.current = load;
  // Only the newest request may update the page: a slow old answer must not win.
  const request = useRef(0);

  const reload = useCallback(async () => {
    const mine = ++request.current;
    try {
      const value = await latest.current();
      if (mine === request.current) {
        setData(value);
        setError(null);
      }
    } catch (e) {
      if (mine === request.current) setError(String(e));
    }
  }, []);

  useEffect(() => {
    void reload();
    const ifVisible = () => {
      if (document.visibilityState === "visible") void reload();
    };
    const timer = setInterval(ifVisible, EVERY_MS);
    document.addEventListener("visibilitychange", ifVisible);
    window.addEventListener("focus", ifVisible);
    return () => {
      request.current++;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", ifVisible);
      window.removeEventListener("focus", ifVisible);
    };
  }, [key, reload]);

  return { data, error, reload };
}
