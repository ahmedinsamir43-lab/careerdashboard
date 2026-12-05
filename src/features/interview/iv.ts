/**
 * Reine Hilfsfunktionen des Interview Centers (ohne React): Kategorien, Zeitangaben, Platzhalter,
 * STAR-Vollständigkeit. Die verbindliche Logik (Erzeugung, Analyse) liegt in Rust (`interview::*`).
 */
import type { IvCategory, IvQuestion, IvResearch } from "@/lib/types";

export const CATEGORY: Record<IvCategory, { label: string; color: string }> = {
  personal: { label: "Persönlich", color: "var(--c-primary)" },
  motivation: { label: "Motivation", color: "var(--c-ai)" },
  technical: { label: "Fachlich", color: "var(--c-warning)" },
  situational: { label: "Situativ (STAR)", color: "var(--c-success)" },
  reverse: { label: "Rückfragen", color: "var(--c-muted)" },
};
export const CATEGORY_KEYS = Object.keys(CATEGORY) as IvCategory[];

/** Kategorien, für die eine STAR-Antwort erwartet wird */
export const isStar = (c: IvCategory) => c === "technical" || c === "situational";

export const STAR_FIELDS = [
  { key: "situation", label: "Situation", hint: "Wo, wann, Ausgangslage" },
  { key: "task", label: "Aufgabe", hint: "Ihr Ziel bzw. Ihre Verantwortung" },
  { key: "action", label: "Vorgehen", hint: "Was Sie konkret getan haben (ich-Form)" },
  { key: "result", label: "Ergebnis", hint: "Messbares Ergebnis, Gelerntes – nur belegbare Werte" },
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

export const SOURCE_KIND: Record<string, string> = { website: "Website", wikipedia: "Wikipedia", manual: "Eigene Quelle" };
export const SOURCE_STATUS: Record<string, { label: string; color: string }> = {
  ok: { label: "abgerufen", color: "var(--c-success)" },
  error: { label: "Fehler", color: "var(--c-danger)" },
  blocked: { label: "robots.txt", color: "var(--c-warning)" },
  skipped: { label: "übersprungen", color: "var(--c-subtle)" },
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
