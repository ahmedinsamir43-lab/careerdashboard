/**
 * Oberflächensprache DE/EN (O3). Schlüssel ist der deutsche Text selbst: fehlt eine Übersetzung,
 * erscheint Deutsch (nie ein leerer oder technischer Schlüssel). Umgestellte Bereiche siehe
 * `TRANSLATED_AREAS`; ein Test prüft, dass dort jeder `t("…")`-Text übersetzt ist.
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

/** Zahlen-/Datumslocale passend zur Sprache. */
export function locale(): string {
  return current === "en" ? "en-GB" : "de-DE";
}

/** Bereiche, deren Texte vollständig übersetzt sind (wird in den Einstellungen angezeigt). */
export const TRANSLATED_AREAS = ["Navigation", "Kopfzeile", "Dashboard", "Analytics", "Projektpräsentation", "Einstellungen (Darstellung, Datenschutz, Demo, System, Backups)", "Statusnamen"];
