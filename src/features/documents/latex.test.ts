import { describe, expect, it } from "vitest";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { escapeLatex, generateDocument, parseBlocks, parseInline, sourceToModel, splitSource, fillEntry, replaceLetterBody } from "./latex";
import { CV_CLASSIC, LETTER_CLASSIC, suggestMapping, detectMacros, templateFromRow } from "./templates";
import { DEFAULT_SETTINGS, exportFileName, type DocModel, type PmNode } from "./model";
import { newModel, period, type ProfileData } from "./fromProfile";

const t = (text: string, marks?: PmNode["marks"]): PmNode => (marks ? { type: "text", text, marks } : { type: "text", text });

const SAMPLE: PmNode = {
  type: "doc",
  content: [
    { type: "heading", attrs: { level: 1 }, content: [t("Berufserfahrung")] },
    {
      type: "cvEntry",
      content: [
        { type: "cvDate", content: [t("03/2021 – 12/2023")] },
        { type: "cvTitle", content: [t("Werkstudent Controlling")] },
        { type: "cvMeta", content: [t("Muster & Co. KG, Gütersloh")] },
        { type: "bulletList", content: [{ type: "listItem", content: [{ type: "paragraph", content: [t("Reporting mit 100 % Abdeckung")] }] }] },
      ],
    },
    { type: "paragraph", content: [t("Fett", [{ type: "bold" }]), t(" und "), t("kursiv", [{ type: "italic" }]), t(" mit "), t("Link", [{ type: "link", attrs: { href: "https://example.org/a#b" } }])] },
    { type: "paragraph", attrs: { textAlign: "center" }, content: [t("Zentriert"), { type: "hardBreak" }, t("Zeile 2")] },
    { type: "paragraph" },
    { type: "orderedList", content: [{ type: "listItem", content: [{ type: "paragraph", content: [t("Eins")] }] }, { type: "listItem", content: [{ type: "paragraph", content: [t("Zwei_$")] }] }] },
    { type: "table", content: [
      { type: "tableRow", content: [{ type: "tableHeader", content: [{ type: "paragraph", content: [t("Jahr")] }] }, { type: "tableHeader", content: [{ type: "paragraph", content: [t("Wert")] }] }] },
      { type: "tableRow", content: [{ type: "tableCell", content: [{ type: "paragraph", content: [t("2024")] }] }, { type: "tableCell", content: [{ type: "paragraph", content: [t("42")] }] }] },
    ] },
    { type: "horizontalRule" },
    { type: "pageBreak" },
    { type: "rawLatex", attrs: { code: "\\unbekanntesMakro[x]{y}" } },
    { type: "paragraph", attrs: { indent: 2 }, content: [t("Eingerückt", [{ type: "textStyle", attrs: { fontSize: "0.9em" } }])] },
  ],
};

function model(content: PmNode, language = "de"): DocModel {
  return {
    version: 1,
    template: CV_CLASSIC.id,
    meta: { name: "Erika Mustermann", headline: "Controllerin", email: "erika@example.org", phone: "+49 1", address: "Musterweg 1, 33330 Gütersloh", language },
    settings: { ...DEFAULT_SETTINGS },
    content,
  };
}

describe("LaTeX-Generator", () => {
  it("escaped alle Sonderzeichen", () => {
    expect(escapeLatex("100 % & $5 #1 a_b {x} ~ ^ \\")).toBe(
      "100 \\% \\& \\$5 \\#1 a\\_b \\{x\\} \\textasciitilde{} \\textasciicircum{} \\textbackslash{}",
    );
  });

  it("ist deterministisch und erzeugt die erwarteten Konstrukte", () => {
    const a = generateDocument(model(SAMPLE), CV_CLASSIC);
    expect(generateDocument(model(SAMPLE), CV_CLASSIC)).toBe(a);
    expect(a).toContain("\\cvsection{Berufserfahrung}");
    expect(a).toContain("\\cventry{03/2021 – 12/2023}{Werkstudent Controlling}{Muster \\& Co. KG, Gütersloh}{\\begin{itemize}");
    expect(a).toContain("Reporting mit 100 \\% Abdeckung");
    expect(a).toContain("\\href{https://example.org/a\\#b}{Link}");
    expect(a).toContain("\\begin{center}\nZentriert\\\\\nZeile 2\n\\end{center}");
    expect(a).toContain("\\item Zwei\\_\\$");
    expect(a).toContain("\\textbf{Jahr} & \\textbf{Wert} \\\\");
    expect(a).toContain("\\unbekanntesMakro[x]{y}");
    expect(a).toContain("\\newcommand{\\metaname}{Erika Mustermann}");
    expect(a.indexOf("\\begin{document}")).toBeLessThan(a.indexOf("\\makeheader\n"));
  });

  it("Round-Trip Modell → LaTeX → Modell → LaTeX ist stabil", () => {
    const m = model(SAMPLE);
    const src = generateDocument(m, CV_CLASSIC);
    const back = sourceToModel(src, m, CV_CLASSIC);
    expect(back.preambleOverride).toBeNull();
    expect(back.meta.name).toBe("Erika Mustermann");
    expect(back.meta.address).toBe("Musterweg 1, 33330 Gütersloh");
    expect(generateDocument(back, CV_CLASSIC)).toBe(src);
    expect(back.content).toEqual(SAMPLE);
  });

  it("geänderte Präambel wird als Override erhalten", () => {
    const m = model(SAMPLE);
    const src = generateDocument(m, CV_CLASSIC).replace("\\pagestyle{empty}", "\\pagestyle{plain}");
    const back = sourceToModel(src, m, CV_CLASSIC);
    expect(back.preambleOverride).toContain("\\pagestyle{plain}");
    expect(generateDocument(back, CV_CLASSIC)).toBe(src);
  });

  it("Parser erhält unbekannte Makros und Umgebungen", () => {
    const blocks = parseBlocks("Text \\foo{a}{b} mehr\n\n\\begin{multicols}{2}\nx\n\n y\n\\end{multicols}\n\n% Kommentar\n\\section*{Titel}", {
      mapping: CV_CLASSIC.mapping, head: "", foot: "",
    });
    expect(blocks[0]).toEqual({ type: "paragraph", content: [t("Text "), { type: "rawInline", attrs: { code: "\\foo{a}{b}" } }, t(" mehr")] });
    expect(blocks[1]).toEqual({ type: "rawLatex", attrs: { code: "\\begin{multicols}{2}\nx\n\n y\n\\end{multicols}" } });
    expect(blocks[2]).toEqual({ type: "rawLatex", attrs: { code: "% Kommentar" } });
    expect(blocks[3]).toEqual({ type: "heading", attrs: { level: 1 }, content: [t("Titel")] });
  });

  it("Inline-Parser: Escapes, Marken, Ligaturen", () => {
    expect(parseInline("A \\& B --- \\textbf{\\textit{C}}")).toEqual([t("A & B — "), t("C", [{ type: "italic" }, { type: "bold" }])]);
  });

  it("moderncv-Mapping: 6-Argument-Station mit leeren Zusatzfeldern", () => {
    const pre = "\\documentclass[11pt]{moderncv}\n\\moderncvstyle{classic}";
    const mapping = suggestMapping(pre);
    expect(mapping.entry).toBe("\\cventry{date}{title}{meta}{}{}{body}");
    expect(fillEntry(mapping.entry, { date: "2020", title: "T", meta: "M", body: "B" })).toBe("\\cventry{2020}{T}{M}{}{}{B}");
    const ctx = { mapping, head: "", foot: "" };
    expect(parseBlocks("\\cventry{2020}{T}{M}{}{}{B}", ctx)[0].type).toBe("cvEntry");
    // Nicht abbildbare Zusatzargumente → verlustfrei als Roh-LaTeX
    expect(parseBlocks("\\cventry{2020}{T}{M}{Stadt}{}{B}", ctx)[0]).toEqual({
      type: "rawLatex", attrs: { code: "\\cventry{2020}{T}{M}{Stadt}{}{B}" },
    });
  });

  it("erkennt Makros in importierten Präambeln", () => {
    const m = detectMacros("\\newcommand{\\mysection}[1]{x}\\newcommand\\jobentry[4]{y}\\NewDocumentCommand{\\foo}{m o m}{}");
    expect(m.get("mysection")).toBe(1);
    expect(m.get("jobentry")).toBe(4);
    expect(m.get("foo")).toBe(2);
    expect(suggestMapping("\\newcommand{\\mysection}[1]{x}\\newcommand\\jobentry[4]{y}")).toEqual({
      section: "mysection", subsection: "subsection*", entry: "\\jobentry{date}{title}{meta}{body}",
    });
  });

  it("Anschreiben-Vorlage enthält Kopf- und Fußmakros", () => {
    const m = newModel("cover_letter", null, "de", "ACME GmbH", "Data Analyst");
    const src = generateDocument(m, LETTER_CLASSIC);
    expect(src).toContain("\\newcommand{\\metarecipient}{ACME GmbH}");
    expect(src).toContain("\\newcommand{\\metasubject}{Bewerbung als Data Analyst}");
    expect(src).toMatch(/\\makeheader\nSehr geehrte Damen und Herren,/);
    expect(src).toContain("\\makefooter\n% CAREEROS-BODY-END");
    const back = sourceToModel(src, m, LETTER_CLASSIC);
    expect(generateDocument(back, LETTER_CLASSIC)).toBe(src);
  });

  it("splitSource ohne CAREER-OS-Marker (fremdes Dokument)", () => {
    const s = splitSource("\\documentclass{article}\n\\begin{document}\nHallo\n\\end{document}\n");
    expect(s).toEqual({ preamble: "\\documentclass{article}", body: "Hallo", meta: {} });
  });
});

describe("Dateinamen und Profil", () => {
  it("Dateinamenschema", () => {
    expect(exportFileName("cv", "Arvato", "Samir", "Ahmedin")).toBe("Lebenslauf_Arvato_Samir_Ahmedin");
    expect(exportFileName("cover_letter", "Dr. Oetker / KG", "Max", "Müller")).toBe("Anschreiben_Dr.-Oetker-KG_Max_Müller");
    expect(exportFileName("cv", null, "Max", "Müller")).toBe("Lebenslauf_Max_Müller");
  });

  it("Zeiträume", () => {
    expect(period("2021-03-01", "2023-12-01", false, "de")).toBe("03/2021 – 12/2023");
    expect(period("2021-03-01", null, true, "de")).toBe("seit 03/2021");
    expect(period(null, null, false, "en")).toBe("");
  });

  it("CV aus Profil übernimmt nur vorhandene Daten", () => {
    const data = {
      profile: { first_name: "Erika", last_name: "Mustermann", headline: "", email: "e@x.de", phone: "", street: "", postal_code: "", city: "", website: "", linkedin: "", github: "", summary: "", interests: "" },
      education: [], projects: [], certificates: [], languages: [],
      experience: [{ id: 1, sort_order: 0, company: "ACME", title: "Analyst", location: "", start_date: "2022-01-01", end_date: null, current: true, description: "- A\n- B", result: "" }],
      skills: [{ id: 1, sort_order: 0, name: "SQL", category: "technical" }],
    } as unknown as ProfileData;
    const m = newModel("cv", data, "de");
    expect(m.meta.name).toBe("Erika Mustermann");
    expect(m.meta.headline).toBe("");
    const types = m.content.content!.map((n) => n.type);
    expect(types).toEqual(["heading", "cvEntry", "heading", "paragraph"]);
    const src = generateDocument(m, CV_CLASSIC);
    expect(src).toContain("\\cventry{seit 01/2022}{Analyst}{ACME}{\\begin{itemize}\n  \\item A\n  \\item B\n\\end{itemize}}");
  });

  it("importierte Vorlage: Präambel unverändert + Ersatzmakros", () => {
    const tpl = templateFromRow({ id: 3, name: "Meine", kind: "cv", engine: "xelatex", preamble: "\\documentclass{article}\n\\usepackage{fontspec}", mapping: "{}", notes: "" });
    const src = generateDocument({ ...model(SAMPLE), template: tpl.id }, tpl);
    expect(src.startsWith("% Erzeugt von CAREER OS – Vorlage: Meine\n\\documentclass{article}\n\\usepackage{fontspec}\n% CAREER OS")).toBe(true);
    expect(src).toContain("\\careerossection{Berufserfahrung}");
  });
});

// Echte Kompilierung, falls pdflatex installiert ist (lokal/CI); sonst übersprungen und gekennzeichnet.
const hasPdflatex = spawnSync("pdflatex", ["--version"]).status === 0;
const hasGerman = hasPdflatex && spawnSync("kpsewhich", ["ngerman.ldf"]).stdout?.toString().trim() !== "";

describe.skipIf(!hasPdflatex)("Kompilierung mit pdflatex", () => {
  const compile = (src: string) => {
    const dir = mkdtempSync(join(tmpdir(), "careeros-tex-"));
    try {
      writeFileSync(join(dir, "main.tex"), src);
      execFileSync("pdflatex", ["-interaction=nonstopmode", "-halt-on-error", "-no-shell-escape", "main.tex"], { cwd: dir, stdio: "pipe", timeout: 60_000 });
      return existsSync(join(dir, "main.pdf"));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  };
  const lang = hasGerman ? "de" : "en";
  it(`Lebenslauf-Vorlage mit allen Elementen kompiliert (${lang})`, () => {
    const src = generateDocument(model(SAMPLE, lang), CV_CLASSIC).replace("\\unbekanntesMakro[x]{y}", "% entfernt: undefiniertes Testmakro");
    expect(compile(src)).toBe(true);
  }, 90_000);
  it(`Anschreiben-Vorlage kompiliert (${lang})`, () => {
    const m = newModel("cover_letter", null, lang, "ACME GmbH\nPersonalabteilung", "Data Analyst");
    m.meta = { ...m.meta, name: "Erika Mustermann", address: "Musterweg 1\n33330 Gütersloh", place: "Gütersloh", date: "01.12.2026" };
    expect(compile(generateDocument(m, LETTER_CLASSIC))).toBe(true);
  }, 90_000);
});

describe("LaTeX-Brief: Brieftext ersetzen", () => {
  const src = "\\documentclass{scrlttr2}\n% \\opening{auskommentiert}\n\\begin{document}\n\\begin{letter}{Firma}\n\\opening{Liebes Nordlicht-Team,}\n\nalter Text mit 7,1\\,\\%.\n\nZweiter Absatz.\n\n\\closing{Viele Grüße}\n\\end{letter}\n\\end{document}\n";
  it("ersetzt nur den Text zwischen Anrede und Grußformel und maskiert", () => {
    const out = replaceLetterBody(src, ["Ich freue mich auf euer Team & die Aufgaben.", "  ", "Bis bald – 100 % motiviert."])!;
    expect(out).toContain("\\opening{Liebes Nordlicht-Team,}\n\nIch freue mich auf euer Team \\& die Aufgaben.\n\nBis bald – 100 \\% motiviert.\n\n\\closing{Viele Grüße}");
    expect(out).not.toContain("alter Text");
    expect(out.startsWith("\\documentclass{scrlttr2}\n% \\opening{auskommentiert}")).toBe(true);
  });
  it("ohne Briefstruktur oder Absätze: null", () => {
    expect(replaceLetterBody("\\documentclass{article}\\begin{document}Text\\end{document}", ["x"])).toBeNull();
    expect(replaceLetterBody(src, [" "])).toBeNull();
  });
});
