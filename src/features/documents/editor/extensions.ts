/**
 * Tiptap-Erweiterungen des Document Studio: Stationen (cvEntry), Roh-LaTeX, Seitenumbruch,
 * Bilder aus Dokumentdateien, Einzüge, A4-Seitenaufteilung und Suchen/Ersetzen.
 */
import { Extension, Node, mergeAttributes, type Editor } from "@tiptap/core";
import { ReactNodeViewRenderer } from "@tiptap/react";
import { Plugin, PluginKey, TextSelection, type EditorState, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import type { Node as PmNodeType } from "@tiptap/pm/model";
import { RawLatexView, RawInlineView, DocImageView } from "./nodeViews";
import { t } from "@/lib/i18n";

// ----------------------------------------------------------------------------- Stationen

const textPart = (name: string, cls: string, placeholder: () => string) =>
  Node.create({
    name,
    content: "inline*",
    marks: "_",
    defining: true,
    parseHTML: () => [{ tag: `div[data-${name}]` }],
    renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { [`data-${name}`]: "", class: cls, "data-placeholder": placeholder() }), 0],
  });

export const CvDate = textPart("cvDate", "cv-date", () => t("Zeitraum"));
export const CvTitle = textPart("cvTitle", "cv-title", () => t("Titel"));
export const CvMeta = textPart("cvMeta", "cv-meta", () => t("Organisation, Ort"));

export const CvEntry = Node.create({
  name: "cvEntry",
  group: "block",
  content: "cvDate cvTitle cvMeta (paragraph | bulletList | orderedList)*",
  defining: true,
  isolating: true,
  parseHTML: () => [{ tag: "div[data-cv-entry]" }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-cv-entry": "", class: "cv-entry" }), 0],
  addKeyboardShortcuts() {
    // Enter springt Zeitraum → Titel → Organisation → Beschreibung
    const next = (editor: Editor) => {
      const { $from } = editor.state.selection;
      const t = $from.parent.type.name;
      if (t !== "cvDate" && t !== "cvTitle" && t !== "cvMeta") return false;
      const after = $from.after();
      if (t === "cvMeta" && after === $from.end(-1)) {
        return editor.chain().insertContentAt(after, { type: "paragraph" }).setTextSelection(after + 1).run();
      }
      return editor.commands.setTextSelection(after + 1);
    };
    return { Enter: ({ editor }) => next(editor as Editor), Tab: ({ editor }) => next(editor as Editor) };
  },
});

export function newEntryNode(editor: Editor): PmNodeType {
  const s = editor.schema;
  return s.nodes.cvEntry.create(null, [s.nodes.cvDate.create(), s.nodes.cvTitle.create(), s.nodes.cvMeta.create(), s.nodes.paragraph.create()]);
}

// ----------------------------------------------------------------------------- Roh-LaTeX

export const RawLatex = Node.create({
  name: "rawLatex",
  group: "block",
  atom: true,
  selectable: true,
  addAttributes: () => ({ code: { default: "" } }),
  parseHTML: () => [{ tag: "div[data-raw-latex]", getAttrs: (el) => ({ code: (el as HTMLElement).textContent ?? "" }) }],
  renderHTML: ({ node }) => ["div", { "data-raw-latex": "", class: "raw-latex" }, node.attrs.code],
  addNodeView: () => ReactNodeViewRenderer(RawLatexView),
});

export const RawInline = Node.create({
  name: "rawInline",
  group: "inline",
  inline: true,
  atom: true,
  addAttributes: () => ({ code: { default: "" } }),
  parseHTML: () => [{ tag: "code[data-raw-inline]", getAttrs: (el) => ({ code: (el as HTMLElement).textContent ?? "" }) }],
  renderHTML: ({ node }) => ["code", { "data-raw-inline": "", class: "raw-inline" }, node.attrs.code],
  addNodeView: () => ReactNodeViewRenderer(RawInlineView, { as: "span" }),
});

export const PageBreak = Node.create({
  name: "pageBreak",
  group: "block",
  atom: true,
  selectable: true,
  parseHTML: () => [{ tag: "div[data-page-break]" }],
  renderHTML: () => ["div", { "data-page-break": "", class: "page-break", contenteditable: "false" }, t("Seitenumbruch")],
});

export const DocImage = Node.create({
  name: "docImage",
  group: "block",
  atom: true,
  selectable: true,
  draggable: true,
  addAttributes: () => ({ src: { default: "" }, width: { default: 40 } }),
  parseHTML: () => [{ tag: "figure[data-doc-image]" }],
  renderHTML: ({ HTMLAttributes }) => ["figure", mergeAttributes(HTMLAttributes, { "data-doc-image": "" })],
  addNodeView: () => ReactNodeViewRenderer(DocImageView),
});

// ----------------------------------------------------------------------------- Einzug

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    indent: { indent: () => ReturnType; outdent: () => ReturnType };
    search: {
      setSearch: (query: string, caseSensitive?: boolean) => ReturnType;
      nextMatch: (dir?: 1 | -1) => ReturnType;
      replaceMatch: (replacement: string) => ReturnType;
      replaceAll: (replacement: string) => ReturnType;
    };
  }
}

export const Indent = Extension.create({
  name: "indent",
  addGlobalAttributes: () => [
    {
      types: ["paragraph"],
      attributes: {
        indent: {
          default: 0,
          parseHTML: (el) => Number(el.getAttribute("data-indent") ?? 0),
          renderHTML: (attrs) => (attrs.indent ? { "data-indent": attrs.indent, style: `margin-left:${attrs.indent * 1.5}em` } : {}),
        },
      },
    },
  ],
  addCommands() {
    const change = (delta: number) => () => ({ tr, state, dispatch }: { tr: Transaction; state: EditorState; dispatch?: (tr: Transaction) => void }) => {
      let changed = false;
      state.doc.nodesBetween(state.selection.from, state.selection.to, (node, pos) => {
        if (node.type.name === "paragraph") {
          const next = Math.max(0, Math.min(4, Number(node.attrs.indent ?? 0) + delta));
          if (next !== node.attrs.indent) {
            tr.setNodeMarkup(pos, undefined, { ...node.attrs, indent: next });
            changed = true;
          }
        }
      });
      if (changed && dispatch) dispatch(tr);
      return changed;
    };
    return { indent: change(1), outdent: change(-1) };
  },
});

// ----------------------------------------------------------------------------- Seitenaufteilung

export interface PageMetrics {
  /** alle Werte in CSS-Pixeln (96 dpi) */
  contentHeight: number;
  marginTop: number;
  marginBottom: number;
  gap: number;
}

export const MM = 96 / 25.4;
export const A4 = { width: 210 * MM, height: 297 * MM };

const paginationKey = new PluginKey<DecorationSet>("pagination");

function gapWidget(fill: number, m: PageMetrics, page: number) {
  return () => {
    const el = document.createElement("div");
    el.className = "page-gap";
    el.contentEditable = "false";
    el.setAttribute("aria-hidden", "true");
    el.style.height = `${fill + m.marginBottom + m.gap + m.marginTop}px`;
    const band = document.createElement("div");
    band.className = "page-gap-band";
    band.style.top = `${fill + m.marginBottom}px`;
    band.style.height = `${m.gap}px`;
    band.textContent = t("Seite {n}", { n: page });
    el.appendChild(band);
    return el;
  };
}

/**
 * Misst die Höhen der Blöcke und fügt Seitenlücken als Widget-Dekorationen ein (dynamische
 * Seitenaufteilung, D3). Es ist eine Annäherung: verbindlich ist das kompilierte PDF (D13).
 */
export const Pagination = Extension.create<{ metrics: () => PageMetrics; onPages: (n: number) => void }>({
  name: "pagination",
  addOptions: () => ({ metrics: () => ({ contentHeight: 1000, marginTop: 60, marginBottom: 60, gap: 24 }), onPages: () => {} }),
  addProseMirrorPlugins() {
    const opts = this.options;
    let signature = "";
    return [
      new Plugin<DecorationSet>({
        key: paginationKey,
        state: {
          init: () => DecorationSet.empty,
          apply: (tr, old) => {
            const next = tr.getMeta(paginationKey) as DecorationSet | undefined;
            return next ?? old.map(tr.mapping, tr.doc);
          },
        },
        props: { decorations: (state) => paginationKey.getState(state) },
        view: (view: EditorView) => {
          let frame = 0;
          const measure = () => {
            frame = 0;
            if (!view.dom.isConnected) return;
            const m = opts.metrics();
            const widgets: { pos: number; fill: number }[] = [];
            let y = 0;
            view.state.doc.forEach((node, offset) => {
              const dom = view.nodeDOM(offset) as HTMLElement | null;
              if (!dom || !(dom instanceof HTMLElement)) return;
              const cs = getComputedStyle(dom);
              const h = dom.offsetHeight + parseFloat(cs.marginTop || "0") + parseFloat(cs.marginBottom || "0");
              if (node.type.name === "pageBreak") {
                widgets.push({ pos: offset + node.nodeSize, fill: Math.max(0, m.contentHeight - y - h) });
                y = 0;
                return;
              }
              if (y > 0 && y + h > m.contentHeight) {
                widgets.push({ pos: offset, fill: Math.max(0, m.contentHeight - y) });
                y = 0;
              }
              y += h;
              while (y > m.contentHeight) y -= m.contentHeight; // Block länger als eine Seite
            });
            const sig = `${m.contentHeight}|${m.marginTop}|${m.marginBottom}|` + widgets.map((w) => `${w.pos}:${Math.round(w.fill)}`).join(",");
            const pages = widgets.length + 1;
            view.dom.style.paddingBottom = `${m.marginBottom + Math.max(0, m.contentHeight - y)}px`;
            opts.onPages(pages);
            if (sig === signature) return;
            signature = sig;
            const decos = widgets.map((w, i) =>
              Decoration.widget(w.pos, gapWidget(w.fill, m, i + 2), { side: -1, key: `gap-${i}-${Math.round(w.fill)}`, ignoreSelection: true }),
            );
            view.dispatch(view.state.tr.setMeta(paginationKey, DecorationSet.create(view.state.doc, decos)).setMeta("addToHistory", false));
          };
          const schedule = () => {
            if (!frame) frame = requestAnimationFrame(measure);
          };
          schedule();
          const ro = new ResizeObserver(schedule);
          ro.observe(view.dom);
          return {
            update: schedule,
            destroy: () => {
              ro.disconnect();
              if (frame) cancelAnimationFrame(frame);
            },
          };
        },
      }),
    ];
  },
});

/** Erzwingt eine Neuberechnung (z. B. nach Änderung von Rändern oder Schriftgröße). */
export function repaginate(editor: Editor) {
  editor.view.dispatch(editor.state.tr.setMeta("addToHistory", false));
}

// ----------------------------------------------------------------------------- Suchen & Ersetzen

interface SearchState {
  query: string;
  caseSensitive: boolean;
  matches: { from: number; to: number }[];
  index: number;
  decos: DecorationSet;
}

export const searchKey = new PluginKey<SearchState>("search");

function findMatches(doc: PmNodeType, query: string, cs: boolean) {
  const out: { from: number; to: number }[] = [];
  if (!query) return out;
  const q = cs ? query : query.toLowerCase();
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    // Text des Absatzes mit Positionszuordnung
    let text = "";
    const map: number[] = [];
    node.forEach((child, off) => {
      if (child.isText) {
        for (let k = 0; k < child.text!.length; k++) map.push(pos + 1 + off + k);
        text += child.text;
      } else {
        map.push(-1);
        text += "￼";
      }
    });
    const hay = cs ? text : text.toLowerCase();
    let i = hay.indexOf(q);
    while (i >= 0) {
      if (map[i] >= 0 && map[i + q.length - 1] >= 0) out.push({ from: map[i], to: map[i + q.length - 1] + 1 });
      i = hay.indexOf(q, i + Math.max(1, q.length));
    }
    return false;
  });
  return out;
}

function buildState(doc: PmNodeType, query: string, cs: boolean, index: number): SearchState {
  const matches = findMatches(doc, query, cs);
  const idx = matches.length ? Math.min(Math.max(0, index), matches.length - 1) : -1;
  const decos = DecorationSet.create(
    doc,
    matches.map((m, i) => Decoration.inline(m.from, m.to, { class: i === idx ? "search-hit current" : "search-hit" })),
  );
  return { query, caseSensitive: cs, matches, index: idx, decos };
}

export const SearchReplace = Extension.create({
  name: "search",
  addProseMirrorPlugins() {
    return [
      new Plugin<SearchState>({
        key: searchKey,
        state: {
          init: (_, state) => buildState(state.doc, "", false, 0),
          apply: (tr, old) => {
            const meta = tr.getMeta(searchKey) as Partial<SearchState> | undefined;
            if (meta) return buildState(tr.doc, meta.query ?? old.query, meta.caseSensitive ?? old.caseSensitive, meta.index ?? old.index);
            if (tr.docChanged && old.query) return buildState(tr.doc, old.query, old.caseSensitive, old.index);
            return old;
          },
        },
        props: { decorations: (state) => searchKey.getState(state)?.decos },
      }),
    ];
  },
  addCommands() {
    const select = (tr: Transaction, st: SearchState) => {
      const m = st.matches[st.index];
      if (m) tr.setSelection(TextSelection.create(tr.doc, m.from, m.to)).scrollIntoView();
      return tr;
    };
    return {
      setSearch:
        (query, caseSensitive = false) =>
        ({ tr, dispatch }) => {
          if (dispatch) dispatch(tr.setMeta(searchKey, { query, caseSensitive, index: 0 }));
          return true;
        },
      nextMatch:
        (dir = 1) =>
        ({ state, tr, dispatch }) => {
          const st = searchKey.getState(state);
          if (!st || !st.matches.length) return false;
          const index = (st.index + dir + st.matches.length) % st.matches.length;
          if (dispatch) dispatch(select(tr.setMeta(searchKey, { index }), { ...st, index }));
          return true;
        },
      replaceMatch:
        (replacement) =>
        ({ state, tr, dispatch }) => {
          const st = searchKey.getState(state);
          const m = st?.matches[st.index];
          if (!st || !m) return false;
          if (dispatch) {
            const marks = state.doc.resolve(m.from + 1).marks();
            if (replacement) tr.replaceWith(m.from, m.to, state.schema.text(replacement, marks));
            else tr.delete(m.from, m.to);
            dispatch(tr);
          }
          return true;
        },
      replaceAll:
        (replacement) =>
        ({ state, tr, dispatch }) => {
          const st = searchKey.getState(state);
          if (!st || !st.matches.length) return false;
          if (dispatch) {
            for (const m of [...st.matches].reverse()) {
              const marks = state.doc.resolve(m.from + 1).marks();
              if (replacement) tr.replaceWith(m.from, m.to, state.schema.text(replacement, marks));
              else tr.delete(m.from, m.to);
            }
            dispatch(tr);
          }
          return true;
        },
    };
  },
});

// ----------------------------------------------------------------------------- Block-Operationen

/** Index des obersten Blocks, der die Auswahl enthält. */
export function topBlockIndex(state: EditorState): number {
  return state.selection.$from.index(0);
}

function blockRange(doc: PmNodeType, index: number): { from: number; to: number } {
  let pos = 0;
  for (let i = 0; i < index; i++) pos += doc.child(i).nodeSize;
  return { from: pos, to: pos + doc.child(index).nodeSize };
}

/** Bereich [start, end) der Blockindizes eines Abschnitts (Überschrift bis vor die nächste gleich-/höherrangige). */
export function sectionRange(doc: PmNodeType, index: number): [number, number] | null {
  let start = index;
  while (start >= 0 && !(doc.child(start).type.name === "heading")) start--;
  if (start < 0) return null;
  const level = Number(doc.child(start).attrs.level);
  let end = start + 1;
  while (end < doc.childCount && !(doc.child(end).type.name === "heading" && Number(doc.child(end).attrs.level) <= level)) end++;
  return [start, end];
}

function rangeOf(doc: PmNodeType, start: number, end: number) {
  const a = blockRange(doc, start);
  const b = blockRange(doc, end - 1);
  return { from: a.from, to: b.to };
}

/** Verschiebt Blöcke [start,end) um eine Einheit nach oben/unten (bei Abschnitten: am Nachbarabschnitt vorbei). */
export function moveBlocks(editor: Editor, unit: "block" | "section", dir: -1 | 1): boolean {
  const { state } = editor;
  const doc = state.doc;
  const idx = topBlockIndex(state);
  const range: [number, number] | null = unit === "block" ? [idx, idx + 1] : sectionRange(doc, idx);
  if (!range) return false;
  const [start, end] = range;
  let target: number;
  if (dir === -1) {
    if (start === 0) return false;
    if (unit === "section") {
      const prev = sectionRange(doc, start - 1);
      target = prev ? prev[0] : start - 1;
    } else target = start - 1;
  } else {
    if (end >= doc.childCount) return false;
    if (unit === "section") {
      const next = sectionRange(doc, end);
      target = next && next[0] === end ? next[1] : end + 1;
    } else target = end + 1;
  }
  const { from, to } = rangeOf(doc, start, end);
  const slice = doc.slice(from, to);
  const tr = state.tr;
  const offsetInRange = state.selection.from - from;
  if (dir === -1) {
    const insertAt = blockRange(doc, target).from;
    tr.delete(from, to).insert(insertAt, slice.content);
    tr.setSelection(TextSelection.near(tr.doc.resolve(Math.min(insertAt + offsetInRange, tr.doc.content.size))));
  } else {
    const insertAt = blockRange(doc, target - 1).to;
    tr.insert(insertAt, slice.content).delete(from, to);
    const newFrom = insertAt - (to - from);
    tr.setSelection(TextSelection.near(tr.doc.resolve(Math.min(newFrom + offsetInRange, tr.doc.content.size))));
  }
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

export function duplicateBlocks(editor: Editor, unit: "block" | "section"): boolean {
  const { state } = editor;
  const idx = topBlockIndex(state);
  const r = unit === "block" ? ([idx, idx + 1] as [number, number]) : sectionRange(state.doc, idx);
  if (!r) return false;
  const { from, to } = rangeOf(state.doc, r[0], r[1]);
  editor.view.dispatch(state.tr.insert(to, state.doc.slice(from, to).content).scrollIntoView());
  return true;
}

export function deleteBlocks(editor: Editor, unit: "block" | "section"): boolean {
  const { state } = editor;
  const idx = topBlockIndex(state);
  const r = unit === "block" ? ([idx, idx + 1] as [number, number]) : sectionRange(state.doc, idx);
  if (!r) return false;
  const { from, to } = rangeOf(state.doc, r[0], r[1]);
  const tr = state.tr.delete(from, to);
  if (tr.doc.childCount === 0) tr.insert(0, state.schema.nodes.paragraph.create());
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}
