/**
 * Hintergrundaufgaben der Inbox – laufen nur, solange das App-Fenster sichtbar ist (8-GB-Regel):
 * - automatischer Gmail-/Kalender-Abgleich im eingestellten Intervall (nur mit verbundenem Konto)
 * - In-App-Erinnerungen an Termine
 * - Zähler (ungelesen, offene Vorschläge) für die Navigation
 * Bei geschlossener App findet nichts statt; Erinnerungen auf anderen Geräten nur über Google Kalender.
 */
import { create } from "zustand";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { addDays, dueReminders, isoDate } from "@/features/calendar/cal";
import { fmtTime } from "@/lib/domain/format";

export const SETTING_AUTO_SYNC = "inbox.auto_sync_minutes";
export const SETTING_AUTO_STATUS = "inbox.auto_status";
/** Manueller Job-Alert-Import in Job Discovery – standardmäßig ausgeblendet. */
export const SETTING_SHOW_ALERT_IMPORT = "discovery.show_alert_import";

interface InboxState {
  unread: number;
  suggestions: number;
  syncing: boolean;
  lastAuto: number;
  refreshCounts: () => Promise<void>;
}

export const useInbox = create<InboxState>((set) => ({
  unread: 0,
  suggestions: 0,
  syncing: false,
  lastAuto: Date.now(),
  refreshCounts: async () => {
    try {
      const c = await api.inboxCounts();
      set({ unread: c.unread, suggestions: c.suggestions });
    } catch {
      /* Zähler sind unkritisch */
    }
  },
}));

let started = false;
let lastReminderCheck = new Date();

/** Manueller oder automatischer Abgleich: E-Mails, danach Kalender. */
export async function syncAll(trigger: "manual" | "auto"): Promise<string | null> {
  const st = useInbox.getState();
  if (st.syncing) return null;
  useInbox.setState({ syncing: true });
  try {
    const m = await api.mailSync(trigger);
    let msg = `${m.new} neue E-Mail${m.new === 1 ? "" : "s"}`;
    if (m.auto_status) msg += `, ${m.auto_status} Status automatisch gesetzt`;
    try {
      const c = await api.googleCalendarSync(trigger);
      msg += ` · Kalender: ${c.pushed} hochgeladen, ${c.pulled} übernommen`;
    } catch (e) {
      msg += ` · Kalender: ${errorMessage(e)}`;
    }
    useApp.getState().invalidate();
    return msg;
  } finally {
    useInbox.setState({ syncing: false, lastAuto: Date.now() });
    void useInbox.getState().refreshCounts();
  }
}

async function tick() {
  if (document.visibilityState !== "visible") return;
  const now = new Date();
  // Erinnerungen
  try {
    const events = await api.calendarEvents(isoDate(now), isoDate(addDays(now, 8)));
    for (const e of dueReminders(events, lastReminderCheck, now)) {
      useApp.getState().toast("info", `Erinnerung: ${e.title} um ${fmtTime(e.start)}${e.location ? ` · ${e.location}` : ""}`);
    }
  } catch {
    /* ignorieren */
  }
  lastReminderCheck = now;
  // Automatischer Abgleich
  try {
    const settings = await api.settingsGetAll();
    const minutes = Number(settings[SETTING_AUTO_SYNC] ?? 0);
    if (minutes > 0 && Date.now() - useInbox.getState().lastAuto >= minutes * 60_000) {
      const g = await api.googleStatus();
      if (g.accounts.length) {
        const msg = await syncAll("auto");
        if (msg && /^[1-9]/.test(msg)) useApp.getState().toast("info", `Automatischer Abgleich: ${msg}`);
      } else {
        useInbox.setState({ lastAuto: Date.now() });
      }
    }
  } catch {
    /* Fehler stehen in der Sync-Historie */
  }
  await useInbox.getState().refreshCounts();
}

export function startInbox() {
  if (started || api.kind !== "tauri") return;
  started = true;
  void useInbox.getState().refreshCounts();
  void api.onInbox(() => void useInbox.getState().refreshCounts());
  useApp.subscribe((s, prev) => {
    if (s.dataVersion !== prev.dataVersion) void useInbox.getState().refreshCounts();
  });
  setInterval(() => void tick(), 60_000);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") lastReminderCheck = new Date(Math.max(lastReminderCheck.getTime(), Date.now() - 5 * 60_000));
  });
}
