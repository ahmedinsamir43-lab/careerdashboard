/**
 * Deterministischer LaTeX-Generator (Modell → LaTeX) und begrenzter Parser (LaTeX → Modell).
 * Grundsätze (D4, D5): gleiche Eingabe ⇒ gleicher Quelltext; unbekannte Makros/Umgebungen
 * werden nie entfernt, sondern als Roh-LaTeX-Knoten erhalten.
 */
import type { DocModel, PmMark, PmNode } from "./model";
import type { Mapping, TemplateDef } from "./templates";
import { META_BEGIN, META_END } from "./templates";
import { t } from "@/lib/i18n";

// ----------------------------------------------------------------------------- Escaping

const ESCAPES: Record<string, string> = {
  "\\": "\\textbackslash{}",
  "{": "\\{",
  "}": "\\}",
  $: "\\$",
  "&": "\\&",
  "#": "\\#",
  "%": "\\%",
  _: "\\_",
  "^": "\\textasciicircum{}",
  "~": "\\textasciitilde{}",
  " ": "~",
};

export function escapeLatex(s: string): string {
  // Steuerzeichen (außer Zeilenumbruch) entfernen – sie würden die Kompilierung brechen
  // eslint-disable-next-line no-control-regex
  return s.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").replace(/[\\{}$&#%_^~ ]/g, (c) => ESCAPES[c]);
}

/** Wert eines Kopfdaten-Makros; Zeilenumbrüche werden zu \\. */
export function metaValue(s: string): string {
  return s
    .split(/\r?\n/)
    .map((l) => escapeLatex(l.trim()))
    .filter(Boolean)
    .join("\\\\");
}

function escapeUrl(url: string): string {
  return url.replace(/[\\{}]/g, "").replace(/[%#]/g, (c) => `\\${c}`);
}

// ----------------------------------------------------------------------------- Generator

const SIZE_CMDS: [number, string][] = [
  [0.85, "footnotesize"],
  [0.95, "small"],
  [1.1, ""],
  [1.3, "large"],
  [Infinity, "Large"],
];

export const SIZE_EM: Record<string, string> = { footnotesize: "0.8em", small: "0.9em", large: "1.2em", Large: "1.44em" };

function sizeCmd(fontSize: unknown): string {
  const v = parseFloat(String(fontSize ?? ""));
  if (!v || String(fontSize).endsWith("px")) return "";
  return SIZE_CMDS.find(([max]) => v <= max)?.[1] ?? "";
}

function wrapMarks(text: string, marks: PmMark[] = []): string {
  let out = text;
  const has = (t: string) => marks.find((m) => m.type === t);
  if (has("underline")) out = `\\underline{${out}}`;
  if (has("italic")) out = `\\textit{${out}}`;
  if (has("bold")) out = `\\textbf{${out}}`;
  const style = has("textStyle");
  if (style) {
    const color = String(style.attrs?.color ?? "").replace(/^#/, "");
    if (/^[0-9a-fA-F]{6}$/.test(color)) out = `\\textcolor[HTML]{${color.toUpperCase()}}{${out}}`;
    const size = sizeCmd(style.attrs?.fontSize);
    if (size) out = `{\\${size} ${out}}`;
  }
  const link = has("link");
  if (link && typeof link.attrs?.href === "string") out = `\\href{${escapeUrl(link.attrs.href)}}{${out}}`;
  return out;
}

export function genInline(nodes: PmNode[] = []): string {
  let out = "";
  nodes.forEach((n, i) => {
    if (n.type === "text") out += wrapMarks(escapeLatex(n.text ?? ""), n.marks);
    else if (n.type === "hardBreak") out += i === 0 || out.endsWith("\\\\\n") ? "\\mbox{}\\\\\n" : "\\\\\n";
    else if (n.type === "rawInline") out += String(n.attrs?.code ?? "");
  });
  return out;
}

function macroName(name: string): string {
  return name.startsWith("\\") ? name : `\\${name}`;
}

/** Füllt ein Stationsmuster wie "\\cventry{date}{title}{meta}{body}". */
export function fillEntry(pattern: string, values: Record<string, string>): string {
  const m = /^\\([A-Za-z@]+\*?)((?:\{[a-z]*\})+)$/.exec(pattern.trim());
  if (!m) return `\\careerosentry{${values.date}}{${values.title}}{${values.meta}}{${values.body}}`;
  const slots = [...m[2].matchAll(/\{([a-z]*)\}/g)].map((x) => x[1]);
  return `\\${m[1]}${slots.map((s) => `{${s ? (values[s] ?? "") : ""}}`).join("")}`;
}

function genParagraph(n: PmNode): string {
  const inner = genInline(n.content);
  if (!inner.trim()) return "\\vspace{\\baselineskip}";
  const indent = Number(n.attrs?.indent ?? 0);
  let out = inner;
  if (indent > 0) out = `{\\setlength{\\leftskip}{${(indent * 1.5).toFixed(1)}em}${out}\\par}`;
  const align = n.attrs?.textAlign;
  if (align === "center") out = `\\begin{center}\n${out}\n\\end{center}`;
  else if (align === "right") out = `\\begin{flushright}\n${out}\n\\end{flushright}`;
  else if (align === "left") out = `\\begin{flushleft}\n${out}\n\\end{flushleft}`;
  return out;
}

function genList(n: PmNode, mapping: Mapping): string {
  const env = n.type === "orderedList" ? "enumerate" : "itemize";
  const items = (n.content ?? []).map((li) => {
    const parts = (li.content ?? []).map((c) => (c.type === "paragraph" ? genInline(c.content) : genBlock(c, mapping)));
    return `  \\item ${parts.join("\n")}`;
  });
  return `\\begin{${env}}\n${items.join("\n")}\n\\end{${env}}`;
}

function genCell(c: PmNode): string {
  const text = (c.content ?? []).map((p) => genInline(p.content)).join("\\newline ");
  return c.type === "tableHeader" && text ? `\\textbf{${text}}` : text;
}

function genTable(n: PmNode): string {
  const rows = n.content ?? [];
  const cols = Math.max(1, ...rows.map((r) => (r.content ?? []).length));
  const body = rows.map((r) => `${(r.content ?? []).map(genCell).join(" & ")} \\\\`).join("\n");
  return `\\noindent\\begin{tabularx}{\\linewidth}{@{}${"X".repeat(cols)}@{}}\n${body}\n\\end{tabularx}`;
}

export function genBlock(n: PmNode, mapping: Mapping): string {
  switch (n.type) {
    case "paragraph":
      return genParagraph(n);
    case "heading": {
      const macro = n.attrs?.level === 2 ? mapping.subsection : mapping.section;
      return `${macroName(macro)}{${genInline(n.content)}}`;
    }
    case "bulletList":
    case "orderedList":
      return genList(n, mapping);
    case "cvEntry": {
      const [date, title, meta, ...body] = n.content ?? [];
      return fillEntry(mapping.entry, {
        date: genInline(date?.content),
        title: genInline(title?.content),
        meta: genInline(meta?.content),
        body: body.map((b) => genBlock(b, mapping)).join("\n\n"),
      });
    }
    case "table":
      return genTable(n);
    case "docImage": {
      const w = Math.min(100, Math.max(5, Number(n.attrs?.width ?? 40)));
      const src = String(n.attrs?.src ?? "");
      return `\\begin{center}\n\\includegraphics[width=${(w / 100).toFixed(2)}\\linewidth]{${src}}\n\\end{center}`;
    }
    case "horizontalRule":
      return "\\noindent\\rule{\\linewidth}{0.4pt}";
    case "pageBreak":
      return "\\newpage";
    case "rawLatex":
      return String(n.attrs?.code ?? "");
    default:
      return n.content ? genInline(n.content) : "";
  }
}

export const BODY_BEGIN = "% CAREEROS-BODY-BEGIN";
export const BODY_END = "% CAREEROS-BODY-END";

export function generateBody(content: PmNode, mapping: Mapping): string {
  return (content.content ?? []).map((b) => genBlock(b, mapping)).join("\n\n");
}

export function generatePreamble(model: DocModel, tpl: TemplateDef): string {
  return model.preambleOverride?.trim() ? model.preambleOverride.trimEnd() : tpl.preamble(model);
}

/** Vollständiges, kompilierbares LaTeX-Dokument. */
export function generateDocument(model: DocModel, tpl: TemplateDef): string {
  const parts = [
    `% Erzeugt von CAREER OS – Vorlage: ${tpl.name.replace(/\n/g, " ")}`,
    generatePreamble(model, tpl),
    "\\begin{document}",
    BODY_BEGIN,
  ];
  if (tpl.head) parts.push(tpl.head);
  const body = generateBody(model.content, tpl.mapping);
  if (body.trim()) parts.push(body);
  if (tpl.foot) parts.push(tpl.foot);
  parts.push(BODY_END, "\\end{document}", "");
  return parts.join("\n");
}

// ----------------------------------------------------------------------------- Parser

/** Liest eine Gruppe {…} ab Position i (src[i] === "{"); berücksichtigt \{ \}. */
export function readGroup(src: string, i: number, open = "{", close = "}"): [string, number] | null {
  if (src[i] !== open) return null;
  let depth = 0;
  for (let j = i; j < src.length; j++) {
    const c = src[j];
    if (c === "\\") {
      j++;
      continue;
    }
    if (c === "%" ) {
      const nl = src.indexOf("\n", j);
      j = nl < 0 ? src.length : nl;
      continue;
    }
    if (c === open) depth++;
    else if (c === close && --depth === 0) return [src.slice(i + 1, j), j + 1];
  }
  return null;
}

/** Liest Argumente [opt]{a}{b}… ab i; gibt Gruppen und Endposition zurück. */
function readArgs(src: string, i: number, n: number): { args: string[]; opt: string | null; end: number } | null {
  let j = i;
  let opt: string | null = null;
  const k = skipWsInline(src, j);
  if (src[k] === "[") {
    const g = readGroup(src, k, "[", "]");
    if (g) {
      opt = g[0];
      j = g[1];
    }
  }
  const args: string[] = [];
  for (let a = 0; a < n; a++) {
    const p = skipWsInline(src, j);
    const g = readGroup(src, p);
    if (!g) return null;
    args.push(g[0]);
    j = g[1];
  }
  return { args, opt, end: j };
}

function skipWsInline(src: string, i: number): number {
  while (i < src.length && (src[i] === " " || src[i] === "\t" || (src[i] === "\n" && src[i + 1] !== "\n"))) i++;
  return i;
}

/** Ende einer Umgebung \begin{env}…\end{env} inkl. Verschachtelung; gibt [inner, end] zurück. */
function readEnv(src: string, i: number, env: string): [string, number] | null {
  const open = `\\begin{${env}}`;
  const close = `\\end{${env}}`;
  if (!src.startsWith(open, i)) return null;
  let depth = 0;
  let j = i;
  while (j < src.length) {
    if (src.startsWith(open, j)) {
      depth++;
      j += open.length;
    } else if (src.startsWith(close, j)) {
      if (--depth === 0) return [src.slice(i + open.length, j), j + close.length];
      j += close.length;
    } else if (src[j] === "\\") j += 2;
    else if (src[j] === "%") {
      const nl = src.indexOf("\n", j);
      j = nl < 0 ? src.length : nl;
    } else j++;
  }
  return null;
}

const INLINE_ESC: Record<string, string> = {
  "\\&": "&", "\\%": "%", "\\$": "$", "\\#": "#", "\\_": "_", "\\{": "{", "\\}": "}",
  "\\textbackslash{}": "\\", "\\textasciicircum{}": "^", "\\textasciitilde{}": "~", "\\ ": " ", "\\,": " ",
};

function addMark(nodes: PmNode[], mark: PmMark): PmNode[] {
  return nodes.map((n) =>
    n.type === "text" ? { ...n, marks: [...(n.marks ?? []).filter((m) => m.type !== mark.type || mark.type === "textStyle"), mark] } : n,
  );
}

function mergeTextStyle(nodes: PmNode[]): PmNode[] {
  return nodes.map((n) => {
    const styles = (n.marks ?? []).filter((m) => m.type === "textStyle");
    if (styles.length < 2) return n;
    const attrs = Object.assign({}, ...styles.map((s) => s.attrs));
    return { ...n, marks: [...(n.marks ?? []).filter((m) => m.type !== "textStyle"), { type: "textStyle", attrs }] };
  });
}

/** Normalisiert Text: Zeilenumbrüche → Leerzeichen, LaTeX-Ligaturen → Unicode. */
function normText(s: string): string {
  return s.replace(/\s*\n\s*/g, " ").replace(/---/g, "—").replace(/--/g, "–").replace(/~/g, " ");
}

function pushText(out: PmNode[], text: string) {
  if (!text) return;
  const last = out[out.length - 1];
  if (last?.type === "text" && !last.marks?.length) last.text += text;
  else out.push({ type: "text", text });
}

/** Parst Inline-LaTeX (ein Absatz) in Tiptap-Inline-Knoten. */
export function parseInline(src: string): PmNode[] {
  const out: PmNode[] = [];
  let i = 0;
  let buf = "";
  const flush = () => {
    pushText(out, normText(buf));
    buf = "";
  };
  const raw = (code: string) => {
    flush();
    out.push({ type: "rawInline", attrs: { code } });
  };
  while (i < src.length) {
    const c = src[i];
    if (c === "%") {
      const nl = src.indexOf("\n", i);
      const end = nl < 0 ? src.length : nl;
      raw(src.slice(i, end) + "\n");
      i = end + 1;
      continue;
    }
    if (c === "{") {
      const g = readGroup(src, i);
      if (!g) {
        buf += c;
        i++;
        continue;
      }
      const inner = g[0];
      const size = /^\\(footnotesize|small|large|Large)\s+/.exec(inner);
      const color = /^\\color\[HTML\]\{([0-9A-Fa-f]{6})\}\s*/.exec(inner);
      flush();
      if (size) out.push(...addMark(parseInline(inner.slice(size[0].length)), { type: "textStyle", attrs: { fontSize: SIZE_EM[size[1]] } }));
      else if (color) out.push(...addMark(parseInline(inner.slice(color[0].length)), { type: "textStyle", attrs: { color: `#${color[1].toUpperCase()}` } }));
      else if (inner === "") {
        /* leere Gruppe */
      } else raw(src.slice(i, g[1]));
      i = g[1];
      continue;
    }
    if (c !== "\\") {
      buf += c;
      i++;
      continue;
    }
    // Escapes
    const esc = Object.keys(INLINE_ESC).find((k) => src.startsWith(k, i));
    if (esc) {
      buf += INLINE_ESC[esc];
      i += esc.length;
      continue;
    }
    if (src.startsWith("\\\\", i)) {
      flush();
      out.push({ type: "hardBreak" });
      i += 2;
      if (src[i] === "*") i++;
      if (src[i] === "[") i = readGroup(src, i, "[", "]")?.[1] ?? i;
      while (src[i] === "\n" || src[i] === " ") i++;
      continue;
    }
    const name = /^\\([A-Za-z@]+)/.exec(src.slice(i))?.[1];
    if (!name) {
      raw(src.slice(i, i + 2));
      i += 2;
      continue;
    }
    const after = i + 1 + name.length;
    const simple: Record<string, string> = { textbf: "bold", textit: "italic", emph: "italic", underline: "underline" };
    if (simple[name]) {
      const a = readArgs(src, after, 1);
      if (a && a.opt === null) {
        flush();
        out.push(...addMark(parseInline(a.args[0]), { type: simple[name] }));
        i = a.end;
        continue;
      }
    }
    if (name === "href") {
      const a = readArgs(src, after, 2);
      if (a && a.opt === null) {
        flush();
        const href = a.args[0].replace(/\\([%#])/g, "$1");
        out.push(...addMark(parseInline(a.args[1]), { type: "link", attrs: { href } }));
        i = a.end;
        continue;
      }
    }
    if (name === "textcolor") {
      const a = readArgs(src, after, 2);
      if (a && a.opt === "HTML" && /^[0-9A-Fa-f]{6}$/.test(a.args[0])) {
        flush();
        out.push(...addMark(parseInline(a.args[1]), { type: "textStyle", attrs: { color: `#${a.args[0].toUpperCase()}` } }));
        i = a.end;
        continue;
      }
    }
    if (name === "mbox" && src.startsWith("{}", after)) {
      i = after + 2;
      continue;
    }
    // Unbekanntes Makro: mit direkt folgenden Argumenten unverändert erhalten
    let end = after;
    for (;;) {
      if (src[end] === "*" && end === after) {
        end++;
        continue;
      }
      const g = src[end] === "{" ? readGroup(src, end) : src[end] === "[" ? readGroup(src, end, "[", "]") : null;
      if (!g) break;
      end = g[1];
    }
    // Leerzeichen nach Makro ohne Argumente gehört zum Makro (TeX verschluckt es)
    if (end === after && src[end] === " ") end++;
    raw(src.slice(i, end));
    i = end;
  }
  flush();
  // Rand-Leerzeichen entfernen
  const first = out[0];
  if (first?.type === "text") first.text = first.text!.replace(/^\s+/, "");
  const last = out[out.length - 1];
  if (last?.type === "text") last.text = last.text!.replace(/\s+$/, "");
  return mergeTextStyle(out.filter((n) => n.type !== "text" || n.text));
}

function para(content: PmNode[], attrs?: Record<string, unknown>): PmNode {
  const p: PmNode = { type: "paragraph" };
  if (attrs) p.attrs = attrs;
  if (content.length) p.content = content;
  return p;
}

const ALIGN_ENVS: Record<string, string> = { center: "center", flushright: "right", flushleft: "left" };

interface ParseCtx {
  mapping: Mapping;
  head: string;
  foot: string;
}

function entryPattern(mapping: Mapping): { name: string; slots: string[] } | null {
  const m = /^\\([A-Za-z@]+\*?)((?:\{[a-z]*\})+)$/.exec(mapping.entry.trim());
  return m ? { name: m[1], slots: [...m[2].matchAll(/\{([a-z]*)\}/g)].map((x) => x[1]) } : null;
}

/** Parst Block-LaTeX (Dokumentkörper) in Tiptap-Blockknoten. */
export function parseBlocks(src: string, ctx: ParseCtx): PmNode[] {
  const blocks: PmNode[] = [];
  let buf = "";
  const flush = () => {
    if (buf.trim()) {
      // \par trennt Absätze innerhalb eines Puffers
      for (const part of buf.split(/\\par(?![A-Za-z])/)) {
        if (!part.trim()) continue;
        const inl = parseInline(part.trim());
        // Absatz nur aus einem unbekannten Makro → Roh-LaTeX-Block (z. B. \\makecvtitle)
        if (inl.length === 1 && inl[0].type === "rawInline") blocks.push({ type: "rawLatex", attrs: { code: inl[0].attrs!.code } });
        else blocks.push(para(inl));
      }
    }
    buf = "";
  };
  const sectionNames = new Set([ctx.mapping.section, "section", "section*", "cvsection", "careerossection"].map((s) => s.replace(/^\\/, "")));
  const subNames = new Set([ctx.mapping.subsection, "subsection", "subsection*", "cvsubsection", "careerossubsection"].map((s) => s.replace(/^\\/, "")));
  const entry = entryPattern(ctx.mapping);
  const skipMacros = new Set([ctx.head, ctx.foot].filter(Boolean).map((s) => s.replace(/^\\/, "")));

  let i = 0;
  while (i < src.length) {
    // Leerzeile → Absatzende
    const blank = /^\n[ \t]*\n/.exec(src.slice(i));
    if (blank) {
      flush();
      i += blank[0].length;
      continue;
    }
    if (src[i] === "%" && !buf.trim()) {
      const nl = src.indexOf("\n", i);
      const end = nl < 0 ? src.length : nl;
      blocks.push({ type: "rawLatex", attrs: { code: src.slice(i, end) } });
      i = end + 1;
      continue;
    }
    if (src[i] === "{") {
      const indent = !buf.trim() && /^\{\\setlength\{\\leftskip\}\{([\d.]+)em\}/.exec(src.slice(i));
      const g = readGroup(src, i);
      if (indent && g) {
        flush();
        const inner = g[0].slice(indent[0].length - 1).replace(/\\par\s*$/, "");
        blocks.push(para(parseInline(inner), { indent: Math.round(parseFloat(indent[1]) / 1.5) }));
        i = g[1];
        continue;
      }
      // Gruppen vollständig übernehmen (Leerzeilen darin trennen keine Absätze)
      const end = g ? g[1] : i + 1;
      buf += src.slice(i, end);
      i = end;
      continue;
    }
    if (src[i] !== "\\") {
      buf += src[i++];
      continue;
    }
    const rest = src.slice(i);
    const name = /^\\([A-Za-z@]+\*?)/.exec(rest)?.[1];
    const atLineStart = !buf.trim();
    if (name && atLineStart) {
      const after = i + 1 + name.length;
      // Umgebungen
      if (name === "begin") {
        const env = readGroup(src, after)?.[0] ?? "";
        const e = readEnv(src, i, env);
        if (e) {
          if (env === "itemize" || env === "enumerate") {
            flush();
            blocks.push(parseList(e[0], env, ctx));
            i = e[1];
            continue;
          }
          if (ALIGN_ENVS[env]) {
            flush();
            const inner = parseBlocks(e[0].trim(), ctx);
            for (const b of inner) {
              if (b.type === "paragraph") b.attrs = { ...(b.attrs ?? {}), textAlign: ALIGN_ENVS[env] };
              blocks.push(b);
            }
            i = e[1];
            continue;
          }
          if (env === "tabularx") {
            const t = parseTable(e[0]);
            if (t) {
              flush();
              blocks.push(t);
              i = e[1];
              continue;
            }
          }
          flush();
          blocks.push({ type: "rawLatex", attrs: { code: src.slice(i, e[1]) } });
          i = e[1];
          continue;
        }
      }
      if (name === "newpage" || name === "clearpage" || name === "pagebreak") {
        flush();
        blocks.push({ type: "pageBreak" });
        i = after;
        continue;
      }
      if (skipMacros.has(name)) {
        flush();
        i = after;
        continue;
      }
      if (sectionNames.has(name) || subNames.has(name)) {
        const a = readArgs(src, after, 1);
        if (a && a.opt === null) {
          flush();
          blocks.push({ type: "heading", attrs: { level: sectionNames.has(name) ? 1 : 2 }, content: parseInline(a.args[0]) });
          i = a.end;
          continue;
        }
      }
      if (entry && name === entry.name) {
        const a = readArgs(src, after, entry.slots.length);
        const values: Record<string, string> = {};
        let lossless = !!a && a.opt === null;
        if (a) {
          entry.slots.forEach((slot, k) => {
            if (slot) values[slot] = a.args[k];
            else if (a.args[k].trim()) lossless = false;
          });
        }
        if (a && lossless) {
          flush();
          const body = parseBlocks((values.body ?? "").trim(), ctx).filter((b) => b.type !== "heading");
          blocks.push({
            type: "cvEntry",
            content: [
              { type: "cvDate", content: parseInline(values.date ?? "") },
              { type: "cvTitle", content: parseInline(values.title ?? "") },
              { type: "cvMeta", content: parseInline(values.meta ?? "") },
              ...body,
            ].map((n) => (n.content && !n.content.length ? { type: n.type } : n)),
          });
          i = a.end;
          continue;
        }
      }
      if (rest.startsWith("\\vspace{\\baselineskip}")) {
        flush();
        blocks.push(para([]));
        i += "\\vspace{\\baselineskip}".length;
        continue;
      }
      if (rest.startsWith("\\noindent\\rule{\\linewidth}{0.4pt}")) {
        flush();
        blocks.push({ type: "horizontalRule" });
        i += "\\noindent\\rule{\\linewidth}{0.4pt}".length;
        continue;
      }
      if (rest.startsWith("\\noindent\\begin{tabularx}")) {
        const e = readEnv(src, i + "\\noindent".length, "tabularx");
        const t = e && parseTable(e[0]);
        if (e && t) {
          flush();
          blocks.push(t);
          i = e[1];
          continue;
        }
      }
      if (name === "includegraphics") {
        const a = readArgs(src, after, 1);
        if (a) {
          flush();
          const w = /width=([\d.]+)\\linewidth/.exec(a.opt ?? "");
          blocks.push({ type: "docImage", attrs: { src: a.args[0], width: w ? Math.round(parseFloat(w[1]) * 100) : 40 } });
          i = a.end;
          continue;
        }
      }
    }
    // Makro samt direkt folgender Argumente in den Absatzpuffer übernehmen
    let end = i + 1 + (name?.length ?? 1);
    if (name) {
      for (;;) {
        const g = src[end] === "{" ? readGroup(src, end) : src[end] === "[" ? readGroup(src, end, "[", "]") : null;
        if (!g) break;
        end = g[1];
      }
    }
    buf += src.slice(i, end);
    i = end;
  }
  flush();
  return blocks;
}

function splitTop(src: string, sep: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let start = 0;
  for (let j = 0; j < src.length; j++) {
    const c = src[j];
    if (c === "\\" && !src.startsWith(sep, j)) {
      j++;
      continue;
    }
    if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (depth === 0 && src.startsWith(sep, j)) {
      out.push(src.slice(start, j));
      j += sep.length - 1;
      start = j + 1;
    }
  }
  out.push(src.slice(start));
  return out;
}

function parseList(inner: string, env: string, ctx: ParseCtx): PmNode {
  const items = splitTop(inner, "\\item").slice(1);
  return {
    type: env === "enumerate" ? "orderedList" : "bulletList",
    content: items.map((it) => {
      const blocks = parseBlocks(it.replace(/^\s+/, "").trimEnd(), ctx);
      return { type: "listItem", content: blocks.length ? blocks : [para([])] };
    }),
  };
}

function parseTable(inner: string): PmNode | null {
  const spec = readGroup(inner, 0); // {\linewidth}
  if (!spec) return null;
  const colSpec = readGroup(inner, spec[1]);
  if (!colSpec) return null;
  const rows = splitTop(inner.slice(colSpec[1]), "\\\\")
    .map((r) => r.trim())
    .filter(Boolean);
  if (!rows.length) return null;
  return {
    type: "table",
    content: rows.map((r, ri) => ({
      type: "tableRow",
      content: splitTop(r, "&").map((cell) => {
        const t = cell.trim();
        const header = ri === 0 && /^\\textbf\{/.test(t) && readGroup(t, 7)?.[1] === t.length;
        const text = header ? t.slice(8, -1) : t;
        return {
          type: header ? "tableHeader" : "tableCell",
          content: text.split("\\newline ").map((p) => para(parseInline(p))),
        };
      }),
    })),
  };
}

// ----------------------------------------------------------------------------- Dokument-Parser

export interface ParsedSource {
  preamble: string;
  body: string;
  meta: Record<string, string>;
}

function unescapeMeta(v: string): string {
  return v
    .split("\\\\")
    .map((line) => parseInline(line).map((n) => n.text ?? "").join(""))
    .join("\n");
}

/** Zerlegt einen vollständigen Quelltext in Präambel, Körper und Kopfdaten. */
export function splitSource(src: string): ParsedSource | null {
  const b = src.indexOf("\\begin{document}");
  const e = src.lastIndexOf("\\end{document}");
  if (b < 0 || e < b) return null;
  let preamble = src.slice(0, b).replace(/^% Erzeugt von CAREER OS[^\n]*\n/, "").trimEnd();
  let body = src.slice(b + "\\begin{document}".length, e);
  const bb = body.indexOf(BODY_BEGIN);
  const be = body.lastIndexOf(BODY_END);
  if (bb >= 0 && be > bb) body = body.slice(bb + BODY_BEGIN.length, be);
  body = body.replace(/^\s*\n/, "").trimEnd();

  const meta: Record<string, string> = {};
  const mb = preamble.indexOf(META_BEGIN);
  const me = preamble.indexOf(META_END);
  if (mb >= 0 && me > mb) {
    const block = preamble.slice(mb, me);
    for (const m of block.matchAll(/\\newcommand\{\\meta([a-z]+)\}/g)) {
      const g = readGroup(block, (m.index ?? 0) + m[0].length);
      if (g) meta[m[1]] = unescapeMeta(g[0]);
    }
  }
  preamble = preamble.trimEnd();
  return { preamble, body, meta };
}

/**
 * Übernimmt einen im Source-Modus bearbeiteten Quelltext ins Modell.
 * Abweichende Präambel wird als `preambleOverride` gespeichert (nichts geht verloren).
 */
export function sourceToModel(src: string, model: DocModel, tpl: TemplateDef): DocModel {
  const parsed = splitSource(src);
  if (!parsed) throw new Error(t("\\begin{document} … \\end{document} nicht gefunden"));
  const meta = { ...model.meta, ...parsed.meta };
  const candidate: DocModel = { ...model, meta, preambleOverride: null };
  const expected = tpl.preamble(candidate).trimEnd();
  const head = tpl.head.replace(/^\\/, "");
  const foot = tpl.foot.replace(/^\\/, "");
  const blocks = parseBlocks(parsed.body, { mapping: tpl.mapping, head, foot });
  return {
    ...candidate,
    preambleOverride: parsed.preamble === expected ? null : parsed.preamble,
    content: { type: "doc", content: blocks.length ? blocks : [para([])] },
  };
}

/**
 * Ersetzt in einem LaTeX-Brief den Text zwischen `\opening{…}` und `\closing` (Anrede, Grußformel,
 * Kopfdaten und Präambel bleiben). Absätze werden maskiert. null, wenn der Brief diese Struktur nicht hat.
 */
export function replaceLetterBody(src: string, paragraphs: string[]): string | null {
  const m = /^[^%\n]*?\\opening\s*(?=\{)/m.exec(src);
  if (!m) return null;
  const g = readGroup(src, m.index + m[0].length);
  if (!g) return null;
  const close = src.indexOf("\\closing", g[1]);
  const paras = paragraphs.map((p) => escapeLatex(p.trim())).filter(Boolean);
  if (close < 0 || !paras.length) return null;
  return `${src.slice(0, g[1])}\n\n${paras.join("\n\n")}\n\n${src.slice(close)}`;
}
