/**
 * Workflow-Zustand im Frontend: Kennzahlen der Engine (aktive Läufe, offene Freigaben) für Navigation
 * und Hinweise. Die Engine läuft in Rust und meldet Änderungen per Ereignis `workflow-changed`;
 * hier wird nicht gepollt.
 */
import { create } from "zustand";
import { api } from "@/lib/api";
import type { WfStats } from "@/lib/types";
import { useApp } from "@/store";
import { t } from "@/lib/i18n";

interface WfState {
  stats: WfStats | null;
  refresh: () => Promise<void>;
}

export const useWorkflows = create<WfState>((set, get) => ({
  stats: null,
  refresh: async () => {
    try {
      const prev = get().stats;
      const stats = await api.workflowStats();
      set({ stats });
      if (prev && stats.approvals > prev.approvals) {
        const n = stats.approvals - prev.approvals;
        useApp.getState().toast("info", n === 1 ? t("Ein Workflow wartet auf Ihre Freigabe (Workflow Center → Freigaben)") : t("{n} Workflows warten auf Ihre Freigabe (Workflow Center → Freigaben)", { n }));
      }
    } catch {
      /* Kennzahlen sind unkritisch */
    }
  },
}));

let started = false;

export function startWorkflows() {
  if (started) return;
  started = true;
  void useWorkflows.getState().refresh();
  let timer: ReturnType<typeof setTimeout> | undefined;
  void api.onWorkflow(() => {
    // Ereignisse bündeln (ein Lauf meldet mehrere Schritte kurz hintereinander)
    clearTimeout(timer);
    timer = setTimeout(() => {
      void useWorkflows.getState().refresh();
      useApp.getState().invalidate();
    }, 300);
  });
}
