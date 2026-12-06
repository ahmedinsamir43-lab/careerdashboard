import type { Status } from "../types";
import { t } from "../i18n";

export interface StatusMeta {
  id: Status;
  label: string;
  short: string;
  /** Akzentfarbe für Spaltenkopf und Badges */
  color: string;
  /** Position in der Pipeline (0 = Entwurf … 6 = Zusage); Endzustände ohne Fortschritt: -1 */
  stage: number;
  terminal: boolean;
}

export const STATUSES: StatusMeta[] = [
  { id: "draft", get label() { return t("Entwurf"); }, get short() { return t("Entwurf"); }, color: "#64748B", stage: 0, terminal: false },
  { id: "applied", get label() { return t("Beworben"); }, get short() { return t("Beworben"); }, color: "#3478F6", stage: 1, terminal: false },
  { id: "screening", get label() { return t("Screening"); }, get short() { return t("Screening"); }, color: "#06B6D4", stage: 2, terminal: false },
  { id: "interview", get label() { return t("Interview"); }, get short() { return t("Interview"); }, color: "#8B5CF6", stage: 3, terminal: false },
  { id: "second_interview", get label() { return t("Zweitgespräch"); }, get short() { return t("2. Gespräch"); }, color: "#A855F7", stage: 4, terminal: false },
  { id: "offer", get label() { return t("Angebot"); }, get short() { return t("Angebot"); }, color: "#F59E0B", stage: 5, terminal: false },
  { id: "accepted", get label() { return t("Zusage"); }, get short() { return t("Zusage"); }, color: "#22C55E", stage: 6, terminal: true },
  { id: "rejected", get label() { return t("Absage"); }, get short() { return t("Absage"); }, color: "#EF4444", stage: -1, terminal: true },
  { id: "withdrawn", get label() { return t("Zurückgezogen"); }, get short() { return t("Zurückgez."); }, color: "#94A3B8", stage: -1, terminal: true },
];

/** Monatsverlauf (Analytics): verschickt / Einladung / Absage – mit dem Palettenprüfer (dataviz) auf
 *  hellem und dunklem Grund auf Farbsehschwäche-Abstand geprüft; Blau/Lila wären dafür zu ähnlich. */
export const TIMELINE_COLORS = { sent: "#06B6D4", invited: "#8B5CF6", rejected: "#EF4444" } as const;

export const STATUS_ORDER: Status[] = STATUSES.map((s) => s.id);
export const PIPELINE_STAGES = STATUSES.filter((s) => s.stage >= 0);
export const MAX_STAGE = 6;

const byId = new Map(STATUSES.map((s) => [s.id, s]));
export function statusMeta(s: Status): StatusMeta {
  return byId.get(s) ?? STATUSES[0];
}

export function stageOf(s: Status): number {
  return statusMeta(s).stage;
}

export function isActive(s: Status): boolean {
  return !statusMeta(s).terminal;
}

export const REMOTE_LABELS = {
  get onsite() { return t("Vor Ort"); },
  get hybrid() { return t("Hybrid"); },
  get remote() { return t("Remote"); },
} as const;
export const PRIORITY_LABELS: Record<number, string> = {
  get 1() { return t("Hoch"); },
  get 2() { return t("Mittel"); },
  get 3() { return t("Niedrig"); },
};
