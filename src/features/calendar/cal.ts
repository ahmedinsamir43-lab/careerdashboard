/** Reine Kalender-Hilfsfunktionen (lokale Zeit, Wochenbeginn Montag). */
import type { CalEvent } from "@/lib/types";
import { locale, t } from "@/lib/i18n";

export type View = "month" | "week" | "day" | "list";

export const DEFAULT_MINUTES = 60;

export function isoDate(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function parseLocal(s: string): Date {
  const [d, time = "00:00"] = s.split("T");
  const [y, m, day] = d.split("-").map(Number);
  const [hh, mm] = time.split(":").map(Number);
  return new Date(y, m - 1, day, hh || 0, mm || 0);
}

export function addDays(d: Date, n: number): Date {
  const x = new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
  return x;
}

export function startOfWeek(d: Date): Date {
  const wd = (d.getDay() + 6) % 7; // Mo = 0
  return addDays(d, -wd);
}

/** 6 × 7 Tage ab dem Montag vor dem Monatsersten. */
export function monthGrid(d: Date): Date[] {
  const first = new Date(d.getFullYear(), d.getMonth(), 1);
  const start = startOfWeek(first);
  return Array.from({ length: 42 }, (_, i) => addDays(start, i));
}

export function weekDays(d: Date): Date[] {
  const s = startOfWeek(d);
  return Array.from({ length: 7 }, (_, i) => addDays(s, i));
}

/** Abfragebereich [from, to) je Ansicht als YYYY-MM-DD. */
export function rangeFor(view: View, d: Date): { from: string; to: string } {
  switch (view) {
    case "month": {
      const g = monthGrid(d);
      return { from: isoDate(g[0]), to: isoDate(addDays(g[41], 1)) };
    }
    case "week": {
      const w = weekDays(d);
      return { from: isoDate(w[0]), to: isoDate(addDays(w[6], 1)) };
    }
    case "day":
      return { from: isoDate(d), to: isoDate(addDays(d, 1)) };
    case "list":
      return { from: isoDate(d), to: isoDate(addDays(d, 60)) };
  }
}

export function shift(view: View, d: Date, dir: -1 | 1): Date {
  if (view === "month") return new Date(d.getFullYear(), d.getMonth() + dir, 1);
  if (view === "week") return addDays(d, 7 * dir);
  if (view === "list") return addDays(d, 30 * dir);
  return addDays(d, dir);
}

export function endOf(e: Pick<CalEvent, "start" | "end" | "all_day">): Date {
  const s = parseLocal(e.start);
  if (e.end) {
    const x = parseLocal(e.end);
    if (x > s) return x;
  }
  return e.all_day ? addDays(s, 1) : new Date(s.getTime() + DEFAULT_MINUTES * 60_000);
}

/** Einträge, die den Tag berühren (mehrtägige eingeschlossen). */
export function onDay(events: CalEvent[], day: Date): CalEvent[] {
  const a = new Date(day.getFullYear(), day.getMonth(), day.getDate());
  const b = addDays(a, 1);
  return events.filter((e) => parseLocal(e.start) < b && endOf(e) > a);
}

export interface Placed {
  event: CalEvent;
  /** Minuten ab Tagesbeginn (auf den Tag beschnitten) */
  top: number;
  height: number;
  /** Vorbereitungszeit in Minuten (vor `top`) */
  prep: number;
  lane: number;
  lanes: number;
}

/** Ordnet zeitgebundene Termine eines Tages in Spuren an (Überlappungen nebeneinander). */
export function layoutDay(events: CalEvent[], day: Date): Placed[] {
  const a = new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();
  const items = onDay(events, day)
    .filter((e) => !e.all_day)
    .map((e) => {
      const s = Math.max(0, (parseLocal(e.start).getTime() - a) / 60_000);
      const en = Math.min(1440, (endOf(e).getTime() - a) / 60_000);
      return { event: e, top: s, height: Math.max(20, en - s), prep: Math.min(s, e.prep_minutes ?? 0), lane: 0, lanes: 1 };
    })
    .sort((x, y) => x.top - y.top || y.height - x.height);
  // Cluster überlappender Termine bilden, darin Spuren vergeben
  let cluster: Placed[] = [];
  let clusterEnd = -1;
  const flush = () => {
    const n = Math.max(1, ...cluster.map((c) => c.lane + 1));
    cluster.forEach((c) => (c.lanes = n));
    cluster = [];
  };
  for (const it of items) {
    if (it.top >= clusterEnd) {
      flush();
      clusterEnd = -1;
    }
    const used = new Set(cluster.filter((c) => c.top + c.height > it.top).map((c) => c.lane));
    let lane = 0;
    while (used.has(lane)) lane++;
    it.lane = lane;
    cluster.push(it);
    clusterEnd = Math.max(clusterEnd, it.top + it.height);
  }
  flush();
  return items;
}

export const KIND_COLORS: Record<string, string> = {
  interview: "var(--c-primary)",
  deadline: "var(--c-danger)",
  preparation: "var(--c-ai)",
  reminder: "var(--c-warning)",
  task: "var(--c-success)",
  other: "var(--c-muted)",
};

export const KIND_LABELS: Record<string, string> = {
  get interview() { return t("Interview"); },
  get deadline() { return t("Frist"); },
  get preparation() { return t("Vorbereitung"); },
  get reminder() { return t("Erinnerung"); },
  get other() { return t("Termin"); },
  get task() { return t("Aufgabe"); },
};

/** Kurze Wochentagsnamen ab Montag (zur Renderzeit übersetzt). */
export const weekdayNames = () => [t("Mo"), t("Di"), t("Mi"), t("Do"), t("Fr"), t("Sa"), t("So")];

export function title(view: View, d: Date): string {
  const loc = locale();
  if (view === "month") return d.toLocaleDateString(loc, { month: "long", year: "numeric" });
  if (view === "week") {
    const w = weekDays(d);
    return `${w[0].toLocaleDateString(loc, { day: "2-digit", month: "2-digit" })} – ${w[6].toLocaleDateString(loc, { day: "2-digit", month: "2-digit", year: "numeric" })}`;
  }
  if (view === "day") return d.toLocaleDateString(loc, { weekday: "long", day: "2-digit", month: "long", year: "numeric" });
  return t("Ab {date} (60 Tage)", { date: d.toLocaleDateString(loc, { day: "2-digit", month: "2-digit", year: "numeric" }) });
}

/** Fällige Erinnerungen: Termine, deren Erinnerungszeitpunkt in (lastCheck, now] liegt. */
export function dueReminders(events: CalEvent[], lastCheck: Date, now: Date): CalEvent[] {
  return events.filter((e) => {
    if (e.entry !== "appointment" || e.reminder_minutes == null) return false;
    const at = parseLocal(e.start).getTime() - e.reminder_minutes * 60_000;
    return at > lastCheck.getTime() && at <= now.getTime();
  });
}
