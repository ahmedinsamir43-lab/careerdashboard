import type { Status } from "../types";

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
  { id: "draft", label: "Entwurf", short: "Entwurf", color: "#64748B", stage: 0, terminal: false },
  { id: "applied", label: "Beworben", short: "Beworben", color: "#3478F6", stage: 1, terminal: false },
  { id: "screening", label: "Screening", short: "Screening", color: "#06B6D4", stage: 2, terminal: false },
  { id: "interview", label: "Interview", short: "Interview", color: "#8B5CF6", stage: 3, terminal: false },
  { id: "second_interview", label: "Zweitgespräch", short: "2. Gespräch", color: "#A855F7", stage: 4, terminal: false },
  { id: "offer", label: "Angebot", short: "Angebot", color: "#F59E0B", stage: 5, terminal: false },
  { id: "accepted", label: "Zusage", short: "Zusage", color: "#22C55E", stage: 6, terminal: true },
  { id: "rejected", label: "Absage", short: "Absage", color: "#EF4444", stage: -1, terminal: true },
  { id: "withdrawn", label: "Zurückgezogen", short: "Zurückgez.", color: "#94A3B8", stage: -1, terminal: true },
];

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

export const REMOTE_LABELS = { onsite: "Vor Ort", hybrid: "Hybrid", remote: "Remote" } as const;
export const PRIORITY_LABELS: Record<number, string> = { 1: "Hoch", 2: "Mittel", 3: "Niedrig" };
