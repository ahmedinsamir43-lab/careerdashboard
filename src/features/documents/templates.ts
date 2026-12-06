/**
 * Eingebaute LaTeX-Vorlagen und Vorlagen-Abstraktion (D4, D5).
 * Eine Vorlage liefert Präambel + Kopf-/Fußmakros; der Inhalt wird über ein Mapping
 * (Abschnitt, Unterabschnitt, Station) auf Makros der Vorlage abgebildet.
 */
import type { DocKind, DocModel, DocSettings, FontFamily } from "./model";
import { escapeLatex, metaValue } from "./latex";
import { t } from "@/lib/i18n";

export interface Mapping {
  /** Makroname ohne Backslash, z. B. "cvsection" oder "section*" */
  section: string;
  subsection: string;
  /** Muster für Stationen, z. B. "\\cventry{date}{title}{meta}{body}" */
  entry: string;
}

export interface TemplateField {
  key: string;
  label: string;
  multiline?: boolean;
  placeholder?: string;
}

export interface TemplateDef {
  id: string; // "builtin:…" oder "tpl:<id>"
  name: string;
  kinds: DocKind[];
  description: string;
  fields: TemplateField[];
  mapping: Mapping;
  /** Layout-Einstellungen (Schrift, Ränder …) wirken nur bei eingebauten Vorlagen */
  usesSettings: boolean;
  engineFixed?: DocSettings["engine"];
  preamble(model: DocModel): string;
  /** LaTeX direkt nach \begin{document} bzw. vor \end{document} */
  head: string;
  foot: string;
}

export const BUILTIN_MAPPING: Mapping = {
  section: "cvsection",
  subsection: "cvsubsection",
  entry: "\\cventry{date}{title}{meta}{body}",
};

export const META_BEGIN = "% CAREEROS-META-BEGIN";
export const META_END = "% CAREEROS-META-END";

function fontSetup(engine: DocSettings["engine"], font: FontFamily, language: string): string {
  const lines: string[] = [];
  if (engine === "pdflatex") {
    lines.push("\\usepackage[T1]{fontenc}", "\\usepackage[utf8]{inputenc}");
    if (font === "lmodern") lines.push("\\usepackage{lmodern}");
    if (font === "heros") lines.push("\\usepackage{tgheros}", "\\renewcommand{\\familydefault}{\\sfdefault}");
    if (font === "termes") lines.push("\\usepackage{tgtermes}");
    lines.push("\\usepackage{microtype}");
  } else {
    lines.push("\\usepackage{fontspec}");
    if (font === "heros") lines.push("\\setmainfont{TeX Gyre Heros}");
    if (font === "termes") lines.push("\\setmainfont{TeX Gyre Termes}");
  }
  lines.push(`\\usepackage[${language === "en" ? "english" : "ngerman"}]{babel}`);
  return lines.join("\n");
}

/** Kopfdaten als Makros \meta<key>; mehrzeilige Werte mit \\ getrennt. */
export function metaBlock(meta: Record<string, string>, keys: string[]): string {
  const lines = keys.map((k) => `\\newcommand{\\meta${k}}{${metaValue(meta[k] ?? "")}}`);
  return [META_BEGIN, ...lines, META_END].join("\n");
}

function commonPreamble(m: DocModel, extra: string): string {
  const s = m.settings;
  return [
    `\\documentclass[${s.fontSize}pt,a4paper]{article}`,
    `\\usepackage[a4paper,top=${s.marginTop}mm,bottom=${s.marginBottom}mm,left=${s.marginLeft}mm,right=${s.marginRight}mm]{geometry}`,
    fontSetup(s.engine, s.fontFamily, m.meta.language ?? "de"),
    "\\usepackage{xcolor}",
    `\\definecolor{accent}{HTML}{${/^[0-9A-Fa-f]{6}$/.test(s.accent) ? s.accent.toUpperCase() : "1F4E79"}}`,
    "\\usepackage{graphicx}",
    "\\usepackage{enumitem}",
    "\\setlist{leftmargin=1.3em,itemsep=1pt,topsep=2pt,parsep=0pt,partopsep=0pt}",
    "\\usepackage{tabularx}",
    "\\usepackage{setspace}",
    `\\setstretch{${s.lineSpacing.toFixed(2)}}`,
    "\\usepackage[hidelinks]{hyperref}",
    "\\setlength{\\parindent}{0pt}",
    `\\setlength{\\parskip}{${s.paragraphSpacing}pt}`,
    "\\pagestyle{empty}",
    "\\newcommand{\\cvsection}[1]{\\par\\vspace{9pt}{\\color{accent}\\large\\bfseries #1}\\par\\vspace{-5pt}{\\color{accent}\\rule{\\linewidth}{0.6pt}}\\par\\vspace{1pt}}",
    "\\newcommand{\\cvsubsection}[1]{\\par\\vspace{4pt}{\\bfseries #1}\\par}",
    "\\newcommand{\\cventry}[4]{\\par\\noindent\\begin{minipage}[t]{3.1cm}\\raggedright\\small #1\\end{minipage}\\hfill" +
      "\\begin{minipage}[t]{\\dimexpr\\linewidth-3.4cm\\relax}\\setlength{\\parskip}{2pt}\\textbf{#2}" +
      "\\if\\relax\\detokenize{#3}\\relax\\else\\\\{\\itshape #3}\\fi" +
      "\\if\\relax\\detokenize{#4}\\relax\\else\\par #4\\fi\\end{minipage}\\par\\vspace{5pt}}",
    extra,
  ].join("\n");
}

const CV_FIELDS: TemplateField[] = [
  { key: "name", get label() { return t("Name"); } },
  { key: "headline", get label() { return t("Berufsbezeichnung"); } },
  { key: "email", get label() { return t("E-Mail"); } },
  { key: "phone", get label() { return t("Telefon"); } },
  { key: "address", get label() { return t("Adresse"); } },
  { key: "website", get label() { return t("Website / Portfolio"); } },
  { key: "linkedin", label: "LinkedIn" },
  { key: "github", label: "GitHub" },
];

const LETTER_FIELDS: TemplateField[] = [
  { key: "name", get label() { return t("Absender"); } },
  { key: "address", get label() { return t("Absenderadresse"); }, multiline: true },
  { key: "email", get label() { return t("E-Mail"); } },
  { key: "phone", get label() { return t("Telefon"); } },
  { key: "recipient", get label() { return t("Empfänger"); }, multiline: true, get placeholder() { return t("Firma\nAnsprechperson\nStraße\nPLZ Ort"); } },
  { key: "place", get label() { return t("Ort"); } },
  { key: "date", get label() { return t("Datum"); } },
  { key: "subject", get label() { return t("Betreff"); } },
  // Beispiel für Dokumentinhalt – Sprache hängt am Dokument, nicht an der Oberfläche
  { key: "closing", get label() { return t("Grußformel"); }, placeholder: "Mit freundlichen Grüßen" },
];

const metaKeys = (f: TemplateField[]) => f.map((x) => x.key);

export const CV_CLASSIC: TemplateDef = {
  id: "builtin:cv-classic",
  name: "Lebenslauf – Klassisch",
  kinds: ["cv", "project_profile"],
  description: "Tabellarischer Lebenslauf mit Zeitspalte, Akzentfarbe und optionalem Foto. ATS-freundliche Textstruktur.",
  fields: CV_FIELDS,
  mapping: BUILTIN_MAPPING,
  usesSettings: true,
  preamble(m) {
    const contact = ["address", "phone", "email", "website", "linkedin", "github"].filter((k) => (m.meta[k] ?? "").trim());
    const contactLine = contact.map((k) => `\\meta${k}`).join("\\enspace\\textbar\\enspace ");
    const photo = m.settings.photo;
    const textWidth = photo ? "\\dimexpr\\linewidth-3.4cm\\relax" : "\\linewidth";
    const header = [
      "\\newcommand{\\makeheader}{\\noindent",
      `\\begin{minipage}[b]{${textWidth}}`,
      "{\\fontsize{22}{26}\\selectfont\\bfseries\\color{accent}\\metaname}\\par\\vspace{3pt}",
      (m.meta.headline ?? "").trim() ? "{\\large\\metaheadline}\\par\\vspace{5pt}" : "",
      contact.length ? `{\\small ${contactLine}}` : "",
      "\\end{minipage}",
      photo ? `\\hfill\\includegraphics[width=3cm]{${photo}}` : "",
      "\\par\\vspace{8pt}}",
    ]
      .filter(Boolean)
      .join("\n");
    return commonPreamble(m, `${metaBlock(m.meta, metaKeys(CV_FIELDS))}\n${header}`);
  },
  head: "\\makeheader",
  foot: "",
};

export const LETTER_CLASSIC: TemplateDef = {
  id: "builtin:letter-classic",
  name: "Anschreiben – Klassisch",
  kinds: ["cover_letter", "motivation"],
  description: "Brief nach DIN-5008-Aufbau: Absender, Empfänger, Ort/Datum, Betreff, Grußformel.",
  fields: LETTER_FIELDS,
  mapping: BUILTIN_MAPPING,
  usesSettings: true,
  preamble(m) {
    const contact = ["phone", "email"].filter((k) => (m.meta[k] ?? "").trim());
    const sender = ["\\metaaddress", ...contact.map((k) => `\\meta${k}`)].join("\\enspace\\textbar\\enspace ");
    const header = [
      "\\newcommand{\\makeheader}{\\noindent",
      "{\\Large\\bfseries\\color{accent}\\metaname}\\par",
      `{\\small ${(m.meta.address ?? "").trim() ? sender : contact.map((k) => `\\meta${k}`).join("\\enspace\\textbar\\enspace ")}}\\par`,
      "\\vspace{12mm}",
      "\\begin{minipage}[t]{85mm}\\metarecipient\\end{minipage}\\par",
      "\\vspace{10mm}",
      "{\\raggedleft \\metaplace\\if\\relax\\detokenize\\expandafter{\\metaplace}\\relax\\else, \\fi\\metadate\\par}",
      "\\vspace{6mm}",
      "{\\bfseries \\metasubject}\\par\\vspace{5mm}}",
      "\\newcommand{\\makefooter}{\\par\\vspace{6mm}\\metaclosing\\par\\vspace{14mm}\\metaname\\par}",
    ].join("\n");
    return commonPreamble(m, `${metaBlock(m.meta, metaKeys(LETTER_FIELDS))}\n${header}`);
  },
  head: "\\makeheader",
  foot: "\\makefooter",
};

export const BUILTIN_TEMPLATES: TemplateDef[] = [CV_CLASSIC, LETTER_CLASSIC];

/** Anzeigename einer Vorlage in der Oberfläche; `name` bleibt Deutsch (steht als Kommentar im LaTeX). */
export function templateLabel(tpl: { id: string; name: string }): string {
  if (tpl.id === CV_CLASSIC.id) return t("Lebenslauf – Klassisch");
  if (tpl.id === LETTER_CLASSIC.id) return t("Anschreiben – Klassisch");
  return tpl.name;
}

/** Vorlage aus der Datenbank (importiert). Präambel wird unverändert übernommen. */
export interface TemplateRow {
  id: number;
  name: string;
  kind: DocKind | "any";
  engine: DocSettings["engine"];
  preamble: string;
  mapping: string;
  notes: string;
}

/** Ergänzende Ersatzmakros für importierte Vorlagen (\providecommand überschreibt nichts). */
export const IMPORT_FALLBACKS = [
  "% CAREER OS – Ersatzmakros (nur falls die Vorlage sie nicht definiert)",
  "\\providecommand{\\careerossection}[1]{\\par\\medskip\\noindent{\\large\\bfseries #1}\\par\\smallskip}",
  "\\providecommand{\\careerossubsection}[1]{\\par\\smallskip\\noindent{\\bfseries #1}\\par}",
  "\\providecommand{\\careerosentry}[4]{\\par\\noindent\\textbf{#2}\\hfill #1\\if\\relax\\detokenize{#3}\\relax\\else\\\\{\\itshape #3}\\fi\\par #4\\par\\smallskip}",
].join("\n");

export function parseMapping(raw: string | null | undefined): Mapping {
  try {
    const m = JSON.parse(raw ?? "{}") as Partial<Mapping>;
    return {
      section: m.section || "careerossection",
      subsection: m.subsection || "careerossubsection",
      entry: m.entry || "\\careerosentry{date}{title}{meta}{body}",
    };
  } catch {
    return { section: "careerossection", subsection: "careerossubsection", entry: "\\careerosentry{date}{title}{meta}{body}" };
  }
}

export function templateFromRow(row: TemplateRow): TemplateDef {
  const preamble = row.preamble.trimEnd();
  return {
    id: `tpl:${row.id}`,
    name: row.name,
    kinds: row.kind === "any" ? ["cv", "cover_letter", "motivation", "project_profile"] : [row.kind],
    description: row.notes || "Importierte Vorlage",
    fields: [],
    mapping: parseMapping(row.mapping),
    usesSettings: false,
    engineFixed: row.engine,
    preamble: () => `${preamble}\n${IMPORT_FALLBACKS}`,
    head: "",
    foot: "",
  };
}

export function findTemplate(id: string, imported: TemplateRow[]): TemplateDef {
  const b = BUILTIN_TEMPLATES.find((t) => t.id === id);
  if (b) return b;
  const m = /^tpl:(\d+)$/.exec(id);
  const row = m ? imported.find((r) => r.id === Number(m[1])) : undefined;
  return row ? templateFromRow(row) : CV_CLASSIC;
}

/** Erkennt definierte Makros (Name → Argumentanzahl) in einer Präambel – für Mapping-Vorschläge. */
export function detectMacros(preamble: string): Map<string, number> {
  const out = new Map<string, number>();
  const re = /\\(?:newcommand|renewcommand|providecommand)\*?\s*\{?\\([A-Za-z@]+)\}?\s*(?:\[(\d)\])?/g;
  for (const m of preamble.matchAll(re)) out.set(m[1], Number(m[2] ?? 0));
  const re2 = /\\(?:New|Renew|Provide|Declare)DocumentCommand\s*\{?\\([A-Za-z@]+)\}?\s*\{([^}]*)\}/g;
  for (const m of preamble.matchAll(re2)) out.set(m[1], (m[2].match(/[mO]/g) ?? []).filter((c) => c === "m").length);
  const re3 = /\\def\\([A-Za-z@]+)((?:#\d)*)\s*\{/g;
  for (const m of preamble.matchAll(re3)) out.set(m[1], (m[2].match(/#/g) ?? []).length);
  return out;
}

/** Schlägt ein Mapping für eine importierte Präambel vor (deterministisch, ohne KI). */
export function suggestMapping(preamble: string): Mapping {
  const macros = detectMacros(preamble);
  const isModerncv = /\\documentclass(\[[^\]]*\])?\{moderncv\}/.test(preamble);
  if (isModerncv) {
    return { section: "section", subsection: "subsection", entry: "\\cventry{date}{title}{meta}{}{}{body}" };
  }
  const pick = (pred: (name: string, n: number) => boolean) => [...macros].find(([n, a]) => pred(n.toLowerCase(), a))?.[0];
  const section = pick((n, a) => a === 1 && n.includes("section") && !n.includes("sub")) ?? "section*";
  const subsection = pick((n, a) => a === 1 && n.includes("subsection")) ?? "subsection*";
  const entry4 = pick((n, a) => a === 4 && (n.includes("entry") || n.includes("item")));
  return {
    section,
    subsection,
    entry: entry4 ? `\\${entry4}{date}{title}{meta}{body}` : "\\careerosentry{date}{title}{meta}{body}",
  };
}

export function escapeForPreview(s: string): string {
  return escapeLatex(s);
}
