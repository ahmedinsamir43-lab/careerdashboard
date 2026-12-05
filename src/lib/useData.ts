import { useCallback, useEffect, useRef, useState } from "react";
import { useApp } from "../store";
import { errorMessage } from "./api";

/**
 * Lädt Daten und lädt automatisch neu, sobald irgendwo eine Änderung gemeldet wurde
 * (`invalidate`). Bewusst schlank statt eines vollständigen Query-Caches.
 */
export function useData<T>(fetcher: () => Promise<T>, deps: unknown[] = []) {
  const version = useApp((s) => s.dataVersion);
  const [data, setData] = useState<T | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const seq = useRef(0);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const run = useCallback(fetcher, deps);

  useEffect(() => {
    const my = ++seq.current;
    setLoading(true);
    run()
      .then((d) => {
        if (my === seq.current) {
          setData(d);
          setError(null);
        }
      })
      .catch((e) => my === seq.current && setError(errorMessage(e)))
      .finally(() => my === seq.current && setLoading(false));
  }, [run, version]);

  return { data, error, loading, setData };
}

/** Wiederholt `fn` in einem Intervall, solange das Fenster sichtbar ist. */
export function usePolling<T>(fn: () => Promise<T>, intervalMs: number) {
  const [data, setData] = useState<T | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => {
      if (document.visibilityState === "visible") {
        try {
          const d = await fn();
          if (alive) setData(d);
        } catch {
          /* Monitor-Fehler nicht eskalieren */
        }
      }
      if (alive) timer = setTimeout(tick, intervalMs);
    };
    void tick();
    return () => {
      alive = false;
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [intervalMs]);
  return data;
}
