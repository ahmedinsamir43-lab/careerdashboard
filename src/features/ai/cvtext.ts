/** Textgewinnung aus Lebenslauf-Dateien (TEX/TXT im Frontend; PDF via pdf.js; DOCX in Rust). */

/** Grobe LaTeX→Text-Umwandlung: Kommentare, Befehle und Klammern entfernen, Argumente behalten. */
export function texToText(src: string): string {
  return src
    .replace(/(^|[^\\])%.*$/gm, "$1")
    .replace(/\\begin\{document\}/, "\n")
    .replace(/^[\s\S]*?\\begin\{document\}/, "")
    .replace(/\\end\{document\}[\s\S]*$/, "")
    .replace(/\\\\(\[[^\]]*\])?/g, "\n")
    .replace(/\\(par|newline|item)\b/g, "\n")
    .replace(/\\(textbf|textit|emph|underline|href\{[^}]*\}|section\*?|subsection\*?|cvitem|cventry)\s*/g, " ")
    .replace(/\\[a-zA-Z@]+\*?(\[[^\]]*\])?/g, " ")
    .replace(/\\[&%$#_{}~^]/g, (m) => m.slice(1))
    .replace(/[{}]/g, " ")
    .replace(/[ \t]+/g, " ")
    .replace(/\n\s*\n\s*\n+/g, "\n\n")
    .trim();
}

export const MAX_CV_BYTES = 10 * 1024 * 1024;

/** Liest Text aus einer PDF-Datei (max. 10 Seiten) mit pdf.js – lokal, ohne Upload. */
export async function pdfToText(data: ArrayBuffer): Promise<string> {
  const { loadPdfJs } = await import("@/features/documents/editor/PdfView");
  const pdfjs = await loadPdfJs();
  const task = pdfjs.getDocument({ data: new Uint8Array(data) });
  const doc = await task.promise;
  try {
    const parts: string[] = [];
    for (let i = 1; i <= Math.min(doc.numPages, 10); i++) {
      const page = await doc.getPage(i);
      const tc = await page.getTextContent();
      let line = "";
      for (const it of tc.items) {
        if (!("str" in it)) continue;
        line += it.str;
        if (it.hasEOL) {
          parts.push(line);
          line = "";
        } else if (it.str && !it.str.endsWith(" ")) line += " ";
      }
      if (line) parts.push(line);
      parts.push("");
    }
    return parts.join("\n").replace(/[ \t]+/g, " ").replace(/\n{3,}/g, "\n\n").trim();
  } finally {
    void task.destroy();
  }
}
