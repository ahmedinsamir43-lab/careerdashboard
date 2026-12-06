/** KI-Zustand im Frontend: Status (Modell, Modus, Warteschlange) und Ereignisse des Rust-Workers. */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { api } from "@/lib/api";
import type { AiJob, AiJobEvent, AiStatusInfo, AiTokenEvent } from "@/lib/types";
import { useApp } from "@/store";
import { t } from "@/lib/i18n";

interface AiState {
  status: AiStatusInfo | null;
  /** Letztes Ereignis je Auftrag */
  events: Record<number, AiJobEvent>;
  tokens: Record<number, AiTokenEvent>;
  waiting: string;
  /** Zähler für Auftragsereignisse (Listen neu laden) */
  version: number;
  refresh: () => Promise<void>;
}

export const useAi = create<AiState>((set) => ({
  status: null,
  events: {},
  tokens: {},
  waiting: "",
  version: 0,
  refresh: async () => {
    try {
      const status = await api.aiStatus();
      set({ status, waiting: status.waiting });
    } catch {
      /* optional */
    }
  },
}));

export const AGENT_LABEL: Record<string, string> = {
  get job_analyst() { return t("Job Analyst"); },
  get profile_matcher() { return t("Profil-Matching"); },
  get text_editor() { return t("Dokument-Assistent"); },
  get cv_import() { return t("Lebenslauf-Import"); },
  get email() { return t("E-Mail-Assistent"); },
  get research() { return t("Research"); },
  get interview_coach() { return t("Interview Coach"); },
  get cover_letter() { return t("Anschreiben-Agent"); },
  get quality_assurance() { return t("KI-Lektorat"); },
  get analytics() { return t("KI-Bericht"); },
};

let started = false;

export function startAi() {
  if (started) return;
  started = true;
  void useAi.getState().refresh();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const refreshSoon = () => {
    clearTimeout(timer);
    timer = setTimeout(() => void useAi.getState().refresh(), 250);
  };
  void api.onAi(
    (e) => {
      if (e.status === "waiting") {
        useAi.setState({ waiting: e.message });
        return;
      }
      useAi.setState((s) => ({ events: { ...s.events, [e.id]: e }, waiting: "", version: s.version + 1 }));
      if (e.status === "done" || e.status === "error" || e.status === "cancelled") {
        useAi.setState((s) => {
          const { [e.id]: _drop, ...tokens } = s.tokens;
          return { tokens };
        });
        useApp.getState().invalidate();
        if (e.status === "error") useApp.getState().toast("error", `${AGENT_LABEL[e.agent] ?? e.agent}: ${e.message}`);
      }
      refreshSoon();
    },
    (tk) => useAi.setState((s) => ({ tokens: { ...s.tokens, [tk.id]: tk } })),
  );
}

/** Lädt einen Auftrag und aktualisiert ihn bei Ereignissen. */
export function useAiJob(id: number | null): AiJob | null {
  const ev = useAi((s) => (id ? s.events[id] : undefined));
  const [job, setJob] = useState<AiJob | null>(null);
  useEffect(() => {
    if (!id) {
      setJob(null);
      return;
    }
    let alive = true;
    api.aiJob(id).then((j) => alive && setJob(j)).catch(() => alive && setJob(null));
    return () => {
      alive = false;
    };
  }, [id, ev?.status]);
  return job;
}

export const isActive = (s?: string) => s === "queued" || s === "running";

export function fmtDuration(ms: number | null | undefined): string {
  if (ms == null) return "–";
  return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`;
}
