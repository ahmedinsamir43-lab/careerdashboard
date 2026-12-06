/**
 * Dokumentenmodell des Document Studio (D4).
 * Der Inhalt ist ProseMirror-/Tiptap-JSON; Kopfdaten (Name, Kontakt, Empfänger …) und
 * Layout-Einstellungen liegen getrennt, damit Vorlagen sie frei platzieren können.
 */

import { t } from "@/lib/i18n";

export type DocKind = "cv" | "cover_letter" | "motivation" | "project_profile";
export type Engine = "pdflatex" | "xelatex" | "lualatex";
export type FontFamily = "lmodern" | "heros" | "termes";

export interface PmMark {
  type: string;
  attrs?: Record<string, unknown>;
}

export interface PmNode {
  type: string;
  attrs?: Record<string, unknown>;
  content?: PmNode[];
  text?: string;
  marks?: PmMark[];
}

export interface DocSettings {
  fontFamily: FontFamily;
  fontSize: 10 | 11 | 12;
  /** Seitenränder in mm */
  marginTop: number;
  marginBottom: number;
  marginLeft: number;
  marginRight: number;
  lineSpacing: number; // 1.0 – 2.0
  paragraphSpacing: number; // pt zwischen Absätzen
  accent: string; // Hex ohne #
  engine: Engine;
  /** Dateiname des Fotos in den Dokumentdateien (optional) */
  photo: string | null;
}

export interface DocModel {
  version: 1;
  /** "builtin:<id>" oder "tpl:<id>" (importierte Vorlage) */
  template: string;
  meta: Record<string, string>;
  settings: DocSettings;
  content: PmNode;
  /** Präambel aus dem Source-Modus, falls dort geändert (hat dann Vorrang vor der Vorlage) */
  preambleOverride?: string | null;
}

export const KIND_LABEL: Record<DocKind, string> = {
  cv: "Lebenslauf",
  cover_letter: "Anschreiben",
  motivation: "Motivationsschreiben",
  project_profile: "Projektprofil",
};

/** Anzeigename der Dokumentart in der Oberfläche; `KIND_LABEL` bleibt Deutsch (Titel, Dateinamen). */
export function kindLabel(k: DocKind): string {
  return ({ cv: t("Lebenslauf"), cover_letter: t("Anschreiben"), motivation: t("Motivationsschreiben"), project_profile: t("Projektprofil") })[k];
}

export const DEFAULT_SETTINGS: DocSettings = {
  fontFamily: "lmodern",
  fontSize: 11,
  marginTop: 20,
  marginBottom: 20,
  marginLeft: 22,
  marginRight: 22,
  lineSpacing: 1.1,
  paragraphSpacing: 4,
  accent: "1F4E79",
  engine: "pdflatex",
  photo: null,
};

export function emptyDoc(): PmNode {
  return { type: "doc", content: [{ type: "paragraph" }] };
}

export function parseModel(raw: string | null | undefined): DocModel | null {
  if (!raw) return null;
  try {
    const m = JSON.parse(raw) as Partial<DocModel>;
    if (!m || m.version !== 1 || !m.content) return null;
    return {
      version: 1,
      template: m.template ?? "builtin:cv-classic",
      meta: m.meta ?? {},
      settings: { ...DEFAULT_SETTINGS, ...(m.settings ?? {}) },
      content: m.content,
      preambleOverride: m.preambleOverride ?? null,
    };
  } catch {
    return null;
  }
}

/** Reiner Text eines Knotens (für Suche, Dateinamen, Diff). */
export function plainText(node: PmNode): string {
  if (node.text) return node.text;
  if (node.type === "hardBreak") return "\n";
  if (node.type === "rawLatex") return String(node.attrs?.code ?? "");
  const inner = (node.content ?? []).map(plainText);
  const isBlockContainer = ["doc", "bulletList", "orderedList", "listItem", "cvEntry", "table", "tableRow", "tableCell", "tableHeader"].includes(node.type);
  return inner.join(isBlockContainer ? "\n" : "");
}

/**
 * Dateiname nach Schema `Lebenslauf_<Firma>_<Vorname>_<Nachname>` (D10).
 * Leerzeichen werden zu Bindestrichen, für Windows ungültige Zeichen entfernt.
 */
export function exportFileName(kind: DocKind, company: string | null | undefined, firstName: string, lastName: string): string {
  const clean = (s: string) =>
    s
      .normalize("NFC")
      .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "")
      .trim()
      .replace(/\s+/g, "-");
  return [KIND_LABEL[kind], company, firstName, lastName]
    .map((p) => clean(p ?? ""))
    .filter(Boolean)
    .join("_");
}
