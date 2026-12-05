/**
 * Oberflächensprache DE/EN (O3). Schlüssel ist der deutsche Text selbst: fehlt eine Übersetzung,
 * erscheint Deutsch (nie ein leerer oder technischer Schlüssel). Ein Test prüft, dass jeder
 * `t("…")`-/`tc("…", "…")`-Text eine Übersetzung hat.
 */
import { EN } from "./en";

export type Lang = "de" | "en";

let current: Lang = "de";

export function setLang(l: Lang) {
  current = l;
  if (typeof document !== "undefined") document.documentElement.lang = l;
}

export function getLang(): Lang {
  return current;
}

/** Übersetzt einen deutschen Oberflächentext; `{name}` wird durch `vars.name` ersetzt. */
export function t(de: string, vars?: Record<string, string | number>): string {
  let s = current === "en" ? (EN[de] ?? de) : de;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}

/**
 * Wie `t`, aber für deutsche Texte, die je nach Stelle unterschiedlich übersetzt werden
 * („Wiederholen“ = Redo im Editor, Retry in der Warteschlange). Englischer Schlüssel: `kontext::Text`.
 */
export function tc(context: string, de: string, vars?: Record<string, string | number>): string {
  if (current === "en") {
    const en = EN[`${context}::${de}`];
    if (en !== undefined) return t(en, vars);
  }
  return t(de, vars);
}

/** Zahlen-/Datumslocale passend zur Sprache. */
export function locale(): string {
  return current === "en" ? "en-GB" : "de-DE";
}

/** Übersetzte Bereiche (Stand Phase 8: alle Oberflächenbereiche); je Bereich eine Datei unter `en/`. */
export const TRANSLATED_AREAS = ["Navigation", "Dashboard", "Bewerbungen", "Kalender", "Profil", "Job Discovery", "Dokumente", "Inbox", "Interview Center", "Workflows", "Analytics", "Projektpräsentation", "Einstellungen"];
