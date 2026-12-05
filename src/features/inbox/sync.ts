/**
 * Hintergrundaufgaben der Inbox – laufen nur, solange das App-Fenster sichtbar ist (8-GB-Regel):
 * - automatischer E-Mail-Abgleich (Gmail, GMX/WEB.DE) und Google-Kalender-Abgleich im eingestellten
 *   Intervall (nur mit verbundenem Konto)
 * - In-App-Erinnerungen an Termine
 * - Zähler (ungelesen, offene Vorschläge) für die Navigation
 * Bei geschlossener App findet nichts statt; Erinnerungen auf anderen Geräten nur über Google Kalender.
 */
import { create } from "zustand";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { addDays, dueReminders, isoDate } from "@/features/calendar/cal";
import { fmtTime } from "@/lib/domain/format";
import { t } from "@/lib/i18n";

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

/** Verbundene E-Mail-Konten aller Anbieter (Google + IMAP), sortiert wie die Kontowahl beim Versand. */
export interface ConnectedAccount {
  id: number;
  email: string;
  kind: "google" | "imap";
  provider: string;
  status: "connected" | "error";
  last_error: string;
  last_sync_at: string | null;
}

export async function mailAccounts(): Promise<ConnectedAccount[]> {
  const [g, i] = await Promise.all([api.googleStatus(), api.imapStatus()]);
  return [
    ...g.accounts.map((a) => ({ id: a.id, email: a.email, kind: "google" as const, provider: "Gmail", status: a.status, last_error: a.last_error, last_sync_at: a.last_sync_at })),
    ...i.accounts.map((a) => ({ id: a.id, email: a.email, kind: "imap" as const, provider: a.provider, status: a.status, last_error: a.last_error, last_sync_at: a.last_sync_at })),
  ].sort((a, b) => a.id - b.id);
}

/** Über welches Konto ein Entwurf versendet würde (wie `inbox::send_draft`): Konto der beantworteten E-Mail, sonst das erste. */
export function sendVia(accounts: ConnectedAccount[] | null | undefined, source?: string): string | null {
  if (!accounts?.length) return null;
  const match = source === "gmail" ? accounts.find((a) => a.kind === "google") : source === "imap" ? accounts.find((a) => a.kind === "imap") : undefined;
  return (match ?? accounts[0]).provider;
}

let started = false;
let lastReminderCheck = new Date();

/** Manueller oder automatischer Abgleich: E-Mails, danach Kalender. */
export async function syncAll(trigger: "manual" | "auto"): Promise<string | null> {
  const st = useInbox.getState();
  if (st.syncing) return null;
  useInbox.setState({ syncing: true });
  try {
    const m = await api.mailSync(trigger);
    let msg = m.new === 1 ? t("{n} neue E-Mail", { n: m.new }) : t("{n} neue E-Mails", { n: m.new });
    if (m.auto_status) msg += `, ${t("{n} Status automatisch gesetzt", { n: m.auto_status })}`;
    if (m.errors?.length) msg += ` · ${t("Fehler: {list}", { list: m.errors.join("; ") })}`;
    // Kalenderabgleich nur mit Google-Konto (GMX/WEB.DE: kein Kalenderzugriff)
    if ((await api.googleStatus()).accounts.length) {
      try {
        const c = await api.googleCalendarSync(trigger);
        msg += ` · ${t("Kalender: {pushed} hochgeladen, {pulled} übernommen", { pushed: c.pushed, pulled: c.pulled })}`;
      } catch (e) {
        msg += ` · ${t("Kalender: {error}", { error: errorMessage(e) })}`;
      }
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
      useApp.getState().toast("info", `${t("Erinnerung: {title} um {time}", { title: e.title, time: fmtTime(e.start) })}${e.location ? ` · ${e.location}` : ""}`);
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
      if ((await mailAccounts()).length) {
        const msg = await syncAll("auto");
        if (msg && /^[1-9]/.test(msg)) useApp.getState().toast("info", t("Automatischer Abgleich: {msg}", { msg }));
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
