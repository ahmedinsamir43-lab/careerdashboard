/** Zustand des Suchmonitors (Ereignisse aus Rust): laufender Suchlauf, Protokoll, Benachrichtigungen. */
import { create } from "zustand";
import { api } from "@/lib/api";
import type { DiscoveryProgress, RunSummary } from "@/lib/types";
import { useApp } from "@/store";

export interface MonitorState {
  running: boolean;
  log: DiscoveryProgress[];
  last: RunSummary | null;
  /** Neue, noch nicht angesehene Stellen (Navigationsbadge) */
  newJobs: number;
  /** Benachrichtigungen für neue Top-Treffer */
  notifications: { id: number; title: string; company: string; score: number; at: string }[];
  refresh: () => Promise<void>;
  clearNotifications: () => void;
}

export const useMonitor = create<MonitorState>((set) => ({
  running: false,
  log: [],
  last: null,
  newJobs: 0,
  notifications: [],
  refresh: async () => {
    try {
      const s = await api.discoveryStatus();
      set({ running: s.running, newJobs: s.new_jobs });
    } catch {
      /* Status optional */
    }
  },
  clearNotifications: () => set({ notifications: [] }),
}));

let started = false;

/** Einmalig beim App-Start: Ereignisse abonnieren. */
export function startMonitor() {
  if (started) return;
  started = true;
  void useMonitor.getState().refresh();
  // Badge aktualisieren, wenn sich Daten ändern (z. B. Stelle gesehen/ausgeblendet)
  let t: ReturnType<typeof setTimeout> | undefined;
  useApp.subscribe((s, prev) => {
    if (s.dataVersion === prev.dataVersion) return;
    clearTimeout(t);
    t = setTimeout(() => void useMonitor.getState().refresh(), 300);
  });
  void api.onDiscovery(
    (p) => {
      useMonitor.setState((s) => ({
        running: p.phase !== "done" && p.phase !== "error",
        log: p.phase === "start" ? [p] : [...s.log.slice(-200), p],
      }));
      if (p.phase === "error") useApp.getState().toast("error", p.message);
    },
    (summary) => {
      const at = new Date().toISOString();
      useMonitor.setState((s) => ({
        running: false,
        last: summary,
        notifications: [...summary.highlights.map((h) => ({ ...h, at })), ...s.notifications].slice(0, 30),
      }));
      void useMonitor.getState().refresh();
      useApp.getState().invalidate();
      const top = summary.highlights.length;
      useApp
        .getState()
        .toast(
          summary.status === "error" ? "error" : "info",
          `Suchlauf beendet: ${summary.new} neu${top ? `, ${top} mit hohem Score` : ""}${summary.status === "partial" ? " (einige Quellen mit Fehlern)" : ""}`,
        );
    },
  );
}
