/**
 * Deterministische Kennzahlen aus den gespeicherten Bewerbungsdaten.
 * Alle Werte sind *gemessen* (aus Statushistorie und Datumsfeldern berechnet), keine Schätzungen.
 */
import type { Appointment, ApplicationOverview, Status, StatusHistoryEntry, Task } from "../types";
import { PIPELINE_STAGES, stageOf, isActive } from "./status";
import { daysBetween, parseDate, todayIso, localDateTimeIso } from "./format";
import { t } from "../i18n";

export interface FunnelStep {
  status: Status;
  label: string;
  count: number;
  /** Anteil bezogen auf versendete Bewerbungen */
  rate: number | null;
}

export interface Kpis {
  total: number;
  active: number;
  drafts: number;
  submitted: number;
  rejected: number;
  withdrawn: number;
  reachedInterview: number;
  reachedOffer: number;
  accepted: number;
  invitationRate: number | null;
  offerRate: number | null;
  /** Durchschnittliche Tage bis zur ersten Rückmeldung nach dem Versand */
  avgResponseDays: number | null;
  responsesMeasured: number;
  awaitingResponse: number;
  avgMatchScore: number | null;
  matchScored: number;
  funnel: FunnelStep[];
  statusCounts: Record<Status, number>;
}

function historyByApp(history: StatusHistoryEntry[]) {
  const map = new Map<number, StatusHistoryEntry[]>();
  for (const h of history) {
    const list = map.get(h.application_id) ?? [];
    list.push(h);
    map.set(h.application_id, list);
  }
  for (const list of map.values()) list.sort((a, b) => a.changed_at.localeCompare(b.changed_at) || a.id - b.id);
  return map;
}

/** Höchste erreichte Pipeline-Stufe (aus aktuellem Status und Historie). */
export function reachedStage(app: Pick<ApplicationOverview, "status">, hist: StatusHistoryEntry[]): number {
  let max = stageOf(app.status);
  for (const h of hist) max = Math.max(max, stageOf(h.to_status));
  return max;
}

/** Wurde die Bewerbung versendet? (Statushistorie über Entwurf hinaus oder Bewerbungsdatum gesetzt) */
export function isSubmitted(app: ApplicationOverview, hist: StatusHistoryEntry[]): boolean {
  if (app.applied_on) return true;
  if (reachedStage(app, hist) >= 1) return true;
  // Absage ohne vorherigen Versand ist unplausibel, zählt aber als versendet
  return app.status === "rejected";
}

/** Tage vom Versand bis zum ersten Statuswechsel danach (Rückmeldung des Unternehmens). */
export function responseDays(app: ApplicationOverview, hist: StatusHistoryEntry[]): number | null {
  const sentEntry = hist.find((h) => h.to_status === "applied");
  const sentAt = parseDate(sentEntry?.changed_at ?? app.applied_on);
  if (!sentAt) return null;
  const response = hist.find(
    (h) =>
      parseDate(h.changed_at)! > sentAt &&
      h.to_status !== "applied" &&
      h.to_status !== "draft" &&
      h.to_status !== "withdrawn",
  );
  const respAt = parseDate(response?.changed_at);
  return respAt ? Math.max(0, daysBetween(sentAt, respAt)) : null;
}

export function computeKpis(apps: ApplicationOverview[], history: StatusHistoryEntry[]): Kpis {
  const byApp = historyByApp(history);
  const statusCounts = Object.fromEntries(
    ["draft", "applied", "screening", "interview", "second_interview", "offer", "accepted", "rejected", "withdrawn"].map((s) => [s, 0]),
  ) as Record<Status, number>;

  let submitted = 0;
  let active = 0;
  const stageReached = new Array(7).fill(0) as number[];
  const responses: number[] = [];
  let awaiting = 0;
  const scores: number[] = [];

  for (const app of apps) {
    statusCounts[app.status]++;
    const hist = byApp.get(app.id) ?? [];
    if (!app.archived && isActive(app.status)) active++;
    if (app.match_score != null) scores.push(app.match_score);
    if (!isSubmitted(app, hist)) continue;
    submitted++;
    const stage = Math.max(1, reachedStage(app, hist));
    for (let s = 1; s <= stage; s++) stageReached[s]++;
    const r = responseDays(app, hist);
    if (r != null) responses.push(r);
    else if (app.status === "applied") awaiting++;
  }

  const rate = (n: number) => (submitted > 0 ? n / submitted : null);
  const avg = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);

  return {
    total: apps.length,
    active,
    drafts: statusCounts.draft,
    submitted,
    rejected: statusCounts.rejected,
    withdrawn: statusCounts.withdrawn,
    reachedInterview: stageReached[3],
    reachedOffer: stageReached[5],
    accepted: statusCounts.accepted,
    invitationRate: rate(stageReached[3]),
    offerRate: rate(stageReached[5]),
    avgResponseDays: avg(responses),
    responsesMeasured: responses.length,
    awaitingResponse: awaiting,
    avgMatchScore: avg(scores),
    matchScored: scores.length,
    funnel: PIPELINE_STAGES.filter((s) => s.stage >= 1).map((s) => ({
      status: s.id,
      label: s.label,
      count: stageReached[s.stage],
      rate: rate(stageReached[s.stage]),
    })),
    statusCounts,
  };
}

/** Versendete Bewerbungen pro Kalenderwoche (Montag als Wochenbeginn), letzte `weeks` Wochen. */
export function weeklySubmissions(apps: ApplicationOverview[], weeks = 12, now = new Date()) {
  const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  monday.setDate(monday.getDate() - ((monday.getDay() + 6) % 7));
  const buckets = Array.from({ length: weeks }, (_, i) => {
    const start = new Date(monday);
    start.setDate(start.getDate() - (weeks - 1 - i) * 7);
    return { start, label: `${String(start.getDate()).padStart(2, "0")}.${String(start.getMonth() + 1).padStart(2, "0")}.`, count: 0 };
  });
  for (const a of apps) {
    const d = parseDate(a.applied_on);
    if (!d) continue;
    for (let i = buckets.length - 1; i >= 0; i--) {
      if (d >= buckets[i].start) {
        const end = new Date(buckets[i].start);
        end.setDate(end.getDate() + 7);
        if (d < end) buckets[i].count++;
        break;
      }
    }
  }
  return buckets.map(({ label, count }) => ({ label, count }));
}

export interface Reminder {
  kind: "task_overdue" | "task_today" | "appointment" | "deadline";
  title: string;
  when: string;
  applicationId: number | null;
}

/** Fällige Aufgaben, Termine der nächsten 48 h und Bewerbungsfristen der nächsten 3 Tage. */
export function reminders(
  tasks: Task[],
  appointments: Appointment[],
  apps: ApplicationOverview[],
  now = new Date(),
): Reminder[] {
  const today = todayIso(now);
  const out: Reminder[] = [];
  for (const task of tasks) {
    if (task.done || !task.due_on) continue;
    if (task.due_on < today) out.push({ kind: "task_overdue", title: task.title, when: task.due_on, applicationId: task.application_id });
    else if (task.due_on === today) out.push({ kind: "task_today", title: task.title, when: task.due_on, applicationId: task.application_id });
  }
  const nowIso = localDateTimeIso(now);
  const in48 = localDateTimeIso(new Date(now.getTime() + 48 * 3_600_000));
  for (const a of appointments) {
    if (a.starts_at >= nowIso && a.starts_at <= in48) {
      out.push({ kind: "appointment", title: a.title, when: a.starts_at, applicationId: a.application_id });
    }
  }
  const in3 = todayIso(new Date(now.getTime() + 3 * 86_400_000));
  for (const app of apps) {
    if (app.archived || !app.deadline || app.status !== "draft") continue;
    if (app.deadline >= today && app.deadline <= in3) {
      out.push({ kind: "deadline", title: t("Frist: {company} – {position}", { company: app.company_name, position: app.position }), when: app.deadline, applicationId: app.id });
    }
  }
  return out.sort((a, b) => a.when.localeCompare(b.when));
}
