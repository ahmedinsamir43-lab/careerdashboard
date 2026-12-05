/**
 * Ableitung deutscher und englischer Jobtitel aus dem Master-Profil (deterministisch, ohne KI).
 * Übersetzt werden nur Begriffe aus dem festen Wörterbuch; unbekannte Titel bleiben unverändert.
 */

/** [deutsch, englisch] – längere Begriffe zuerst prüfen */
const PAIRS: [string, string][] = [
  ["softwareentwickler", "software developer"],
  ["anwendungsentwickler", "application developer"],
  ["webentwickler", "web developer"],
  ["entwickler", "developer"],
  ["softwareingenieur", "software engineer"],
  ["ingenieur", "engineer"],
  ["datenanalyst", "data analyst"],
  ["datenwissenschaftler", "data scientist"],
  ["unternehmensberater", "management consultant"],
  ["it-berater", "it consultant"],
  ["berater", "consultant"],
  ["projektmanager", "project manager"],
  ["projektleiter", "project lead"],
  ["produktmanager", "product manager"],
  ["prozessmanager", "process manager"],
  ["qualitätsmanager", "quality manager"],
  ["teamleiter", "team lead"],
  ["abteilungsleiter", "head of department"],
  ["leiter", "head of"],
  ["buchhalter", "accountant"],
  ["finanzbuchhalter", "financial accountant"],
  ["einkäufer", "purchaser"],
  ["vertriebsmitarbeiter", "sales representative"],
  ["vertriebsleiter", "sales manager"],
  ["personalreferent", "hr specialist"],
  ["personalsachbearbeiter", "hr administrator"],
  ["sachbearbeiter", "administrator"],
  ["systemadministrator", "system administrator"],
  ["referent", "specialist"],
  ["assistent", "assistant"],
  ["werkstudent", "working student"],
  ["praktikant", "intern"],
  ["praktikum", "internship"],
  ["trainee", "trainee"],
  ["wirtschaftsinformatiker", "business informatics specialist"],
  ["informatiker", "computer scientist"],
  ["logistiker", "logistics specialist"],
  ["controlling", "controlling"],
  ["marketing", "marketing"],
  ["vertrieb", "sales"],
  ["einkauf", "procurement"],
  ["logistik", "logistics"],
  ["personal", "human resources"],
  ["finanzen", "finance"],
];

const GENDER = /\s*\((?:[mwfdx]\s*[/|,]\s*){1,3}[mwfdx]\)|\s*\b[mwfd]\s*\/\s*[mwfd](\s*\/\s*[mwfdx])?\b|\*in\b|:in\b|\/in\b|\(in\)/gi;

export interface DerivedTitle {
  title: string;
  lang: "de" | "en";
}

/** Bereinigt einen Titel: Klammerzusätze (Abschlüsse, Gender), Mehrfach-Leerzeichen. */
export function cleanTitle(t: string): string {
  return t
    .replace(GENDER, "")
    .replace(/\([^)]*\)/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function titleCase(s: string): string {
  return s.replace(/(^|[\s-])(\p{L})/gu, (_m, a: string, b: string) => a + b.toUpperCase()).replace(/\bIt\b/g, "IT").replace(/\bHr\b/g, "HR");
}

function translate(title: string, from: 0 | 1): string | null {
  let s = ` ${title.toLowerCase()} `;
  let changed = false;
  const pairs = [...PAIRS].sort((a, b) => b[from].length - a[from].length);
  for (const p of pairs) {
    const src = p[from];
    const dst = p[from === 0 ? 1 : 0];
    if (src === dst) continue;
    // Wortanfang; deutsch auch als Wortbestandteil (z. B. „Junior-Softwareentwickler“)
    const re = new RegExp(`(^|[\\s/-])${src.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(in|innen)?(?=[\\s/-]|$)`, "g");
    if (re.test(s)) {
      s = s.replace(re, (_m, pre: string) => `${pre}${dst}`);
      changed = true;
    }
  }
  return changed ? titleCase(s.trim()) : null;
}

/** Leitet Titel aus Kopfzeile und Berufserfahrung ab und ergänzt die jeweils andere Sprache. */
export function deriveTitles(headline: string, experienceTitles: string[], max = 8): DerivedTitle[] {
  const raw = [...headline.split(/[|;·•]| – | - /), ...experienceTitles]
    .map(cleanTitle)
    .filter((t) => t.length >= 3 && t.length <= 80);
  const out: DerivedTitle[] = [];
  const seen = new Set<string>();
  const add = (title: string, lang: "de" | "en") => {
    const k = title.toLowerCase();
    if (!seen.has(k)) {
      seen.add(k);
      out.push({ title, lang });
    }
  };
  for (const t of raw) {
    const toEn = translate(t, 0);
    const toDe = translate(t, 1);
    if (toEn) {
      add(t, "de");
      add(toEn, "en");
    } else if (toDe) {
      add(toDe, "de");
      add(t, "en");
    } else {
      // Unübersetzbar bzw. international (z. B. „Business Analyst“)
      add(t, /[äöüß]/i.test(t) ? "de" : "en");
    }
  }
  return out.slice(0, max);
}

export function parseList(json: string | null | undefined): string[] {
  try {
    const v = JSON.parse(json || "[]") as unknown;
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export function splitInput(s: string): string[] {
  return s
    .split(/[,;\n]/)
    .map((x) => x.trim())
    .filter(Boolean);
}
