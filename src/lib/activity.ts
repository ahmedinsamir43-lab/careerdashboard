/**
 * Zeitmessung für Business Impact (B2): zählt aktive Sekunden je Bereich – nur bei sichtbarem,
 * fokussiertem Fenster und Eingaben in den letzten 60 s. Daten bleiben lokal (SQLite).
 */
import { api } from "./api";
import type { AnArea } from "./types";

const TICK_S = 15;
const IDLE_MS = 60_000;
const FLUSH_MS = 60_000;

let started = false;
let lastInput = 0;
const pending = new Map<AnArea, number>();

export function flushActivity() {
  for (const [area, secs] of pending) {
    if (secs > 0) void api.activityTrack(area, Math.min(300, secs)).catch(() => {});
  }
  pending.clear();
}

export function startActivity(currentArea: () => AnArea) {
  if (started || api.kind === "preview") return;
  started = true;
  const mark = () => (lastInput = Date.now());
  for (const ev of ["keydown", "pointerdown", "wheel", "pointermove"]) window.addEventListener(ev, mark, { passive: true });
  window.setInterval(() => {
    if (document.visibilityState !== "visible" || !document.hasFocus() || Date.now() - lastInput > IDLE_MS) return;
    const a = currentArea();
    pending.set(a, (pending.get(a) ?? 0) + TICK_S);
  }, TICK_S * 1000);
  window.setInterval(flushActivity, FLUSH_MS);
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && flushActivity());
}
