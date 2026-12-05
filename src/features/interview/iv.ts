/**
 * Reine Hilfsfunktionen des Interview Centers (ohne React): Kategorien, Zeitangaben, Platzhalter,
 * STAR-Vollständigkeit. Die verbindliche Logik (Erzeugung, Analyse) liegt in Rust (`interview::*`).
 */
import type { IvCategory, IvQuestion, IvResearch } from "@/lib/types";
import { t, tc } from "@/lib/i18n";

/** Bezeichnungen als Getter: Übersetzung zur Renderzeit. */
export const CATEGORY: Record<IvCategory, { label: string; color: string }> = {
  personal: { get label() { return t("Persönlich"); }, color: "var(--c-primary)" },
  motivation: { get label() { return t("Motivation"); }, color: "var(--c-ai)" },
  technical: { get label() { return t("Fachlich"); }, color: "var(--c-warning)" },
  situational: { get label() { return t("Situativ (STAR)"); }, color: "var(--c-success)" },
  reverse: { get label() { return t("Rückfragen"); }, color: "var(--c-muted)" },
};
export const CATEGORY_KEYS = Object.keys(CATEGORY) as IvCategory[];

/** Kategorien, für die eine STAR-Antwort erwartet wird */
export const isStar = (c: IvCategory) => c === "technical" || c === "situational";

export const STAR_FIELDS = [
  { key: "situation", get label() { return t("Situation"); }, get hint() { return t("Wo, wann, Ausgangslage"); } },
  { key: "task", get label() { return t("Aufgabe"); }, get hint() { return t("Ihr Ziel bzw. Ihre Verantwortung"); } },
  { key: "action", get label() { return t("Vorgehen"); }, get hint() { return t("Was Sie konkret getan haben (ich-Form)"); } },
  { key: "result", get label() { return t("Ergebnis"); }, get hint() { return t("Messbares Ergebnis, Gelerntes – nur belegbare Werte"); } },
] as const;

/** Anzahl ausgefüllter STAR-Felder (0–4) */
export const starFilled = (q: Pick<IvQuestion, "situation" | "task" | "action" | "result">) =>
  STAR_FIELDS.filter((f) => q[f.key].trim() !== "").length;

/** Wurde die Frage vorbereitet? (STAR-Fragen: alle vier Felder bzw. freie Antwort; sonst Antworttext) */
export const isPrepared = (q: IvQuestion) => (isStar(q.category) ? starFilled(q) === 4 || q.answer.trim() !== "" : q.answer.trim() !== "");

/** Sprechdauer in Sekunden (130 Wörter/Minute, Platzhalter zählen nicht) – wie `questions::speaking_seconds` */
export function speakingSeconds(text: string): number {
  const words = text.replace(/\[[^\]]*\]/g, " ").split(/\s+/).filter(Boolean).length;
  return Math.round((words / 130) * 60);
}

/** „45 s“ bzw. „1:30 min“ */
export function fmtSeconds(s: number | null | undefined): string {
  if (s == null || !Number.isFinite(s)) return "–";
  const r = Math.round(s);
  if (r < 60) return `${r} s`;
  return `${Math.floor(r / 60)}:${String(r % 60).padStart(2, "0")} min`;
}

/** Anzahl offener Platzhalter ([Platzhalter: …] / [Placeholder: …]) */
export const placeholderCount = (text: string) => (text.match(/\[(Platzhalter|Placeholder)\b[^\]]*\]/g) ?? []).length;

/** Farbe für einen Heuristik-Punktwert */
export const scoreColor = (s: number | null | undefined) =>
  s == null ? "var(--c-subtle)" : s >= 75 ? "var(--c-success)" : s >= 50 ? "var(--c-warning)" : "var(--c-danger)";

export const SOURCE_KIND: Record<string, string> = { website: "Website", wikipedia: "Wikipedia", get manual() { return t("Eigene Quelle"); } };
export const SOURCE_STATUS: Record<string, { label: string; color: string }> = {
  ok: { get label() { return t("abgerufen"); }, color: "var(--c-success)" },
  error: { get label() { return tc("status", "Fehler"); }, color: "var(--c-danger)" },
  blocked: { label: "robots.txt", color: "var(--c-warning)" },
  skipped: { get label() { return t("übersprungen"); }, color: "var(--c-subtle)" },
};

/**
 * Zitat zu einer KI-Belegkennung („business2“ = 2. Zitat im Abschnitt business), wie `research::ai_input`.
 */
export function quoteForRef(r: Pick<IvResearch, "sections">, ref: string): { text: string; source: number } | null {
  const m = /^([a-z]+)(\d+)$/.exec(ref);
  if (!m) return null;
  return r.sections[m[1]]?.[Number(m[2]) - 1] ?? null;
}

/** Anzahl belegter Zitate einer Recherche */
export const quoteCount = (r: Pick<IvResearch, "sections"> | null | undefined) =>
  r ? Object.values(r.sections).reduce((n, a) => n + (Array.isArray(a) ? a.length : 0), 0) : 0;
