import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { EditorContent, useEditor, useEditorState, type Editor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import TextAlign from "@tiptap/extension-text-align";
import { TextStyle, FontSize, Color } from "@tiptap/extension-text-style";
import { Table, TableRow, TableHeader, TableCell } from "@tiptap/extension-table";
import { Placeholder } from "@tiptap/extensions";
import {
  AlignCenter, AlignJustify, AlignLeft, AlignRight, Bold, ChevronDown, ChevronUp, Code2, Copy, IndentDecrease, IndentIncrease,
  Italic, Link2, List, ListOrdered, Minus, Plus, Redo2, Rows3, Search, SeparatorHorizontal, Table2, Trash2, Underline as UnderlineIcon,
  Undo2, ImagePlus, ZoomIn, ZoomOut, CalendarRange,
} from "lucide-react";
import { cn, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Tooltip } from "@/components/ui";
import { t, tc } from "@/lib/i18n";
import type { DocModel, PmNode } from "../model";
import type { TemplateDef } from "../templates";
import {
  A4, CvDate, CvEntry, CvMeta, CvTitle, DocImage, Indent, MM, PageBreak, Pagination, RawInline, RawLatex, SearchReplace,
  deleteBlocks, duplicateBlocks, moveBlocks, newEntryNode, repaginate, searchKey,
} from "./extensions";
import { AssetUrlContext } from "./nodeViews";

const FONT_CSS: Record<string, string> = {
  lmodern: '"Latin Modern Roman", "CMU Serif", "Computer Modern Serif", Georgia, "Times New Roman", serif',
  heros: '"TeX Gyre Heros", Helvetica, Arial, sans-serif',
  termes: '"TeX Gyre Termes", "Times New Roman", Times, serif',
};

export interface VisualEditorProps {
  model: DocModel;
  template: TemplateDef;
  zoom: number;
  onZoom: (z: number) => void;
  onChange: (content: PmNode) => void;
  onHeaderClick: () => void;
  onInsertImage: () => void;
  assetUrl: (name: string) => string | null;
  onReady?: (editor: Editor | null) => void;
  onPages?: (n: number) => void;
  readOnly?: boolean;
}

export function VisualEditor(p: VisualEditorProps) {
  const s = p.model.settings;
  const metricsRef = useRef({ contentHeight: 0, marginTop: 0, marginBottom: 0, gap: 24 });
  metricsRef.current = {
    contentHeight: A4.height - (s.marginTop + s.marginBottom) * MM,
    marginTop: s.marginTop * MM,
    marginBottom: s.marginBottom * MM,
    gap: 24,
  };
  const onChange = useRef(p.onChange);
  onChange.current = p.onChange;
  const onPages = useRef(p.onPages);
  onPages.current = p.onPages;

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: { levels: [1, 2] },
        blockquote: false,
        code: false,
        codeBlock: false,
        strike: false,
        link: { openOnClick: false, autolink: true, protocols: ["mailto"], HTMLAttributes: { rel: "noopener noreferrer nofollow", target: null } },
      }),
      TextAlign.configure({ types: ["heading", "paragraph"], alignments: ["left", "center", "right", "justify"] }),
      TextStyle,
      FontSize,
      Color,
      Table.configure({ resizable: false }),
      TableRow,
      TableHeader,
      TableCell,
      Placeholder.configure({
        includeChildren: true,
        placeholder: ({ node, editor: e }) =>
          ({ cvDate: t("Zeitraum"), cvTitle: t("Titel / Position"), cvMeta: t("Organisation, Ort") } as Record<string, string>)[node.type.name] ??
          (e.isEmpty ? t("Hier schreiben …") : ""),
      }),
      CvEntry, CvDate, CvTitle, CvMeta, RawLatex, RawInline, PageBreak, DocImage, Indent, SearchReplace,
      Pagination.configure({ metrics: () => metricsRef.current, onPages: (n) => onPages.current?.(n) }),
    ],
    content: p.model.content,
    editable: !p.readOnly,
    editorProps: { attributes: { spellcheck: "true", lang: p.model.meta.language === "en" ? "en" : "de", "aria-label": t("Dokumentinhalt") } },
    onUpdate: ({ editor }) => onChange.current(editor.getJSON() as PmNode),
  });

  useEffect(() => {
    p.onReady?.(editor);
    return () => p.onReady?.(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor]);

  // Inhalt von außen ersetzt (Versionen, Source-Modus) → übernehmen, ohne Verlauf zu verlieren
  useEffect(() => {
    if (!editor) return;
    const current = JSON.stringify(editor.getJSON());
    if (current !== JSON.stringify(p.model.content)) editor.commands.setContent(p.model.content, { emitUpdate: false });
  }, [editor, p.model.content]);

  useEffect(() => {
    if (editor) requestAnimationFrame(() => repaginate(editor));
  }, [editor, s.marginTop, s.marginBottom, s.marginLeft, s.marginRight, s.fontSize, s.fontFamily, s.lineSpacing, s.paragraphSpacing, p.model.meta, p.model.template, s.photo]);

  const pageStyle = {
    width: A4.width,
    minHeight: A4.height,
    padding: `${s.marginTop * MM}px ${s.marginRight * MM}px 0 ${s.marginLeft * MM}px`,
    fontFamily: FONT_CSS[s.fontFamily],
    fontSize: `${s.fontSize}pt`,
    lineHeight: 1.22 * s.lineSpacing,
    "--doc-accent": `#${s.accent}`,
    "--doc-parskip": `${s.paragraphSpacing}pt`,
    "--page-ml": `${s.marginLeft * MM}px`,
    "--page-mr": `${s.marginRight * MM}px`,
  } as React.CSSProperties;

  // Skalierung per transform; Außenhöhe wird nachgeführt
  const inner = useRef<HTMLDivElement>(null);
  const [innerH, setInnerH] = useState(A4.height);
  useEffect(() => {
    const el = inner.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setInnerH(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  return (
    <div className="flex h-full min-h-0 flex-col">
      {editor && !p.readOnly && <Toolbar editor={editor} zoom={p.zoom} onZoom={p.onZoom} onInsertImage={p.onInsertImage} />}
      {editor && <SearchBar editor={editor} />}
      <div className="doc-canvas min-h-0 flex-1 overflow-auto py-6" data-testid="doc-canvas">
        <div style={{ width: A4.width * p.zoom, height: innerH * p.zoom + 8, margin: "0 auto" }}>
          <div ref={inner} style={{ transform: `scale(${p.zoom})`, transformOrigin: "0 0", width: A4.width }}>
            <AssetUrlContext.Provider value={p.assetUrl}>
              <div className="doc-page" style={pageStyle}>
                <DocHeader model={p.model} template={p.template} assetUrl={p.assetUrl} onClick={p.onHeaderClick} />
                <EditorContent editor={editor} />
                <DocFooter model={p.model} template={p.template} onClick={p.onHeaderClick} />
              </div>
            </AssetUrlContext.Provider>
          </div>
        </div>
      </div>
    </div>
  );
}

// ----------------------------------------------------------------------------- Kopf/Fuß-Vorschau

function DocHeader({ model, template, assetUrl, onClick }: { model: DocModel; template: TemplateDef; assetUrl: (n: string) => string | null; onClick: () => void }) {
  const m = model.meta;
  const photo = model.settings.photo ? assetUrl(model.settings.photo) : null;
  if (!template.head) return null;
  const label = t("Kopfdaten bearbeiten");
  if (template.id === "builtin:letter-classic") {
    const sender = [m.address?.split("\n").join(", "), m.phone, m.email].filter((x) => x?.trim()).join("  |  ");
    return (
      <div className="doc-header" role="button" tabIndex={0} aria-label={label} title={label} onClick={onClick} onKeyDown={(e) => e.key === "Enter" && onClick()}>
        <div style={{ fontSize: "1.44em", fontWeight: 700, color: "var(--doc-accent)" }}>{m.name || <Ph>{t("Name")}</Ph>}</div>
        <div style={{ fontSize: "0.9em" }}>{sender || <Ph>{t("Adresse | Telefon | E-Mail")}</Ph>}</div>
        <div style={{ marginTop: 12 * MM, minHeight: "4em", whiteSpace: "pre-line", width: 85 * MM }}>{m.recipient || <Ph>{t("Empfänger")}</Ph>}</div>
        <div style={{ marginTop: 10 * MM, textAlign: "right" }}>{[m.place, m.date].filter((x) => x?.trim()).join(", ") || <Ph>{t("Ort, Datum")}</Ph>}</div>
        <div style={{ marginTop: 6 * MM, marginBottom: 5 * MM, fontWeight: 700 }}>{m.subject || <Ph>{t("Betreff")}</Ph>}</div>
      </div>
    );
  }
  const contact = ["address", "phone", "email", "website", "linkedin", "github"].map((k) => m[k]).filter((x) => x?.trim());
  return (
    <div className="doc-header" role="button" tabIndex={0} aria-label={label} title={label} onClick={onClick} onKeyDown={(e) => e.key === "Enter" && onClick()}
      style={{ display: "flex", alignItems: "flex-end", gap: 0.4 * 10 * MM, marginBottom: 8 }}>
      <div style={{ flex: 1 }}>
        <div style={{ fontSize: "22pt", lineHeight: 1.2, fontWeight: 700, color: "var(--doc-accent)" }}>{m.name || <Ph>{t("Name")}</Ph>}</div>
        {m.headline?.trim() && <div style={{ fontSize: "1.2em", marginTop: 3 }}>{m.headline}</div>}
        <div style={{ fontSize: "0.9em", marginTop: 5 }}>{contact.length ? contact.join("  |  ") : <Ph>{t("Kontaktdaten")}</Ph>}</div>
      </div>
      {model.settings.photo && (photo ? <img src={photo} alt={t("Bewerbungsfoto")} style={{ width: 30 * MM }} /> : <div style={{ width: 30 * MM, height: 40 * MM, border: "1px dashed #ccc" }} />)}
    </div>
  );
}

function DocFooter({ model, template, onClick }: { model: DocModel; template: TemplateDef; onClick: () => void }) {
  if (!template.foot) return null;
  return (
    <div className="doc-header" role="button" tabIndex={0} title={t("Grußformel bearbeiten")} onClick={onClick} onKeyDown={(e) => e.key === "Enter" && onClick()} style={{ marginTop: 6 * MM }}>
      <div>{model.meta.closing || <Ph>{t("Grußformel")}</Ph>}</div>
      <div style={{ marginTop: 14 * MM }}>{model.meta.name}</div>
    </div>
  );
}

const Ph = ({ children }: { children: ReactNode }) => <span style={{ color: "#b0b0b0" }}>{children}</span>;

// ----------------------------------------------------------------------------- Toolbar

function TB({ label, onClick, active, disabled, children, shortcut }: { label: string; onClick: () => void; active?: boolean; disabled?: boolean; children: ReactNode; shortcut?: string }) {
  return (
    <Tooltip content={shortcut ? `${label} (${shortcut.replace("Strg", t("Strg"))})` : label} side="bottom">
      <button
        type="button"
        aria-label={label}
        aria-pressed={active}
        disabled={disabled}
        onMouseDown={(e) => e.preventDefault()}
        onClick={onClick}
        className={cn(
          "flex size-8 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg disabled:opacity-35 [&_svg]:size-4",
          active && "bg-primary/15 text-primary",
        )}
      >
        {children}
      </button>
    </Tooltip>
  );
}

const Sep = () => <div className="mx-1 h-5 w-px bg-line" />;

const SIZES: { label: string; value: string | null }[] = [
  { get label() { return t("Klein"); }, value: "0.8em" },
  { get label() { return t("Etwas kleiner"); }, value: "0.9em" },
  { get label() { return t("Normal"); }, value: null },
  { get label() { return t("Groß"); }, value: "1.2em" },
  { get label() { return t("Sehr groß"); }, value: "1.44em" },
];

function Toolbar({ editor, zoom, onZoom, onInsertImage }: { editor: Editor; zoom: number; onZoom: (z: number) => void; onInsertImage: () => void }) {
  const st = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      underline: e.isActive("underline"),
      link: e.isActive("link"),
      h1: e.isActive("heading", { level: 1 }),
      h2: e.isActive("heading", { level: 2 }),
      bullet: e.isActive("bulletList"),
      ordered: e.isActive("orderedList"),
      align: (["left", "center", "right", "justify"] as const).find((a) => e.isActive({ textAlign: a })) ?? "justify",
      size: (e.getAttributes("textStyle").fontSize as string | undefined) ?? null,
      color: (e.getAttributes("textStyle").color as string | undefined) ?? null,
      inTable: e.isActive("table"),
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
    }),
  });
  const c = () => editor.chain().focus();
  const style = st.h1 ? t("Abschnitt") : st.h2 ? t("Unterabschnitt") : t("Text");
  const insertEntry = () => {
    const { state } = editor;
    const idx = state.selection.$from.index(0);
    let pos = 0;
    for (let i = 0; i <= idx && i < state.doc.childCount; i++) pos += state.doc.child(i).nodeSize;
    editor.chain().focus().insertContentAt(pos, newEntryNode(editor).toJSON()).setTextSelection(pos + 2).run();
  };
  const setLink = () => {
    const prev = editor.getAttributes("link").href as string | undefined;
    const url = window.prompt(t("Link-Adresse (https://… oder mailto:…)"), prev ?? "https://");
    if (url === null) return;
    if (!url.trim()) c().unsetLink().run();
    else if (/^(https?:\/\/|mailto:)/i.test(url.trim())) c().extendMarkRange("link").setLink({ href: url.trim() }).run();
  };

  return (
    <div className="flex flex-wrap items-center gap-0.5 border-b border-line bg-nav px-2 py-1" role="toolbar" aria-label={t("Formatierung")}>
      <TB label={t("Rückgängig")} shortcut="Strg+Z" onClick={() => c().undo().run()} disabled={!st.canUndo}><Undo2 /></TB>
      <TB label={t("Wiederholen")} shortcut="Strg+Y" onClick={() => c().redo().run()} disabled={!st.canRedo}><Redo2 /></TB>
      <Sep />
      <Menu>
        <MenuTrigger asChild>
          <button type="button" className="flex h-8 w-36 items-center justify-between rounded-md border border-line px-2 text-[0.857rem] hover:bg-hover" aria-label={t("Absatzformat")}>
            {style} <ChevronDown className="size-3.5 text-subtle" />
          </button>
        </MenuTrigger>
        <MenuContent align="start" keepFocus>
          <MenuItem onSelect={() => c().setParagraph().run()}>{t("Text")}</MenuItem>
          <MenuItem onSelect={() => c().setHeading({ level: 1 }).run()}>{t("Abschnitt")}</MenuItem>
          <MenuItem onSelect={() => c().setHeading({ level: 2 }).run()}>{t("Unterabschnitt")}</MenuItem>
        </MenuContent>
      </Menu>
      <Menu>
        <MenuTrigger asChild>
          <button type="button" className="flex h-8 w-28 items-center justify-between rounded-md border border-line px-2 text-[0.857rem] hover:bg-hover" aria-label={t("Schriftgröße")}>
            {SIZES.find((x) => x.value === st.size)?.label ?? t("Normal")} <ChevronDown className="size-3.5 text-subtle" />
          </button>
        </MenuTrigger>
        <MenuContent align="start" keepFocus>
          {SIZES.map((x) => (
            <MenuItem key={x.value ?? "normal"} onSelect={() => (x.value ? c().setFontSize(x.value).run() : c().unsetFontSize().run())}>{x.label}</MenuItem>
          ))}
        </MenuContent>
      </Menu>
      <Sep />
      <TB label={t("Fett")} shortcut="Strg+B" onClick={() => c().toggleBold().run()} active={st.bold}><Bold /></TB>
      <TB label={t("Kursiv")} shortcut="Strg+I" onClick={() => c().toggleItalic().run()} active={st.italic}><Italic /></TB>
      <TB label={t("Unterstrichen")} shortcut="Strg+U" onClick={() => c().toggleUnderline().run()} active={st.underline}><UnderlineIcon /></TB>
      <TB label={st.color ? t("Akzentfarbe entfernen") : t("Akzentfarbe")} onClick={() => (st.color ? c().unsetColor().run() : c().setColor(getComputedStyle(editor.view.dom).getPropertyValue("--doc-accent").trim() || "#1F4E79").run())} active={!!st.color}>
        <span className="text-[0.8rem] font-bold" style={{ color: "var(--doc-accent, #1F4E79)", textDecoration: "underline" }}>A</span>
      </TB>
      <TB label={t("Link")} onClick={setLink} active={st.link}><Link2 /></TB>
      <Sep />
      <TB label={t("Linksbündig")} onClick={() => c().setTextAlign("left").run()} active={st.align === "left"}><AlignLeft /></TB>
      <TB label={t("Zentriert")} onClick={() => c().setTextAlign("center").run()} active={st.align === "center"}><AlignCenter /></TB>
      <TB label={t("Rechtsbündig")} onClick={() => c().setTextAlign("right").run()} active={st.align === "right"}><AlignRight /></TB>
      <TB label={t("Blocksatz")} onClick={() => c().unsetTextAlign().run()} active={st.align === "justify"}><AlignJustify /></TB>
      <Sep />
      <TB label={t("Aufzählung")} onClick={() => c().toggleBulletList().run()} active={st.bullet}><List /></TB>
      <TB label={t("Nummerierung")} onClick={() => c().toggleOrderedList().run()} active={st.ordered}><ListOrdered /></TB>
      <TB label={t("Einzug verringern")} onClick={() => (st.bullet || st.ordered ? c().liftListItem("listItem").run() : c().outdent().run())}><IndentDecrease /></TB>
      <TB label={t("Einzug vergrößern")} onClick={() => (st.bullet || st.ordered ? c().sinkListItem("listItem").run() : c().indent().run())}><IndentIncrease /></TB>
      <Sep />
      <Menu>
        <MenuTrigger asChild>
          <button type="button" className="flex h-8 items-center gap-1 rounded-md px-2 text-[0.857rem] text-muted hover:bg-hover hover:text-fg" aria-label={t("Einfügen")}>
            <Plus className="size-4" /> {t("Einfügen")} <ChevronDown className="size-3.5" />
          </button>
        </MenuTrigger>
        <MenuContent align="start" keepFocus>
          <MenuItem onSelect={insertEntry}><CalendarRange className="size-4" /> {t("Station (Zeitraum, Titel, Organisation)")}</MenuItem>
          <MenuItem onSelect={() => c().insertContent({ type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: "Neuer Abschnitt" }] }).run()}><Rows3 className="size-4" /> {t("Abschnitt")}</MenuItem>
          <MenuItem onSelect={() => c().insertTable({ rows: 3, cols: 2, withHeaderRow: true }).run()}><Table2 className="size-4" /> {t("Tabelle")}</MenuItem>
          <MenuItem onSelect={onInsertImage}><ImagePlus className="size-4" /> {t("Bild")}</MenuItem>
          <MenuItem onSelect={() => c().setHorizontalRule().run()}><Minus className="size-4" /> {t("Trennlinie")}</MenuItem>
          <MenuItem onSelect={() => c().insertContent({ type: "pageBreak" }).run()}><SeparatorHorizontal className="size-4" /> {t("Seitenumbruch")}</MenuItem>
          <MenuItem onSelect={() => c().insertContent({ type: "rawLatex", attrs: { code: "% eigenes LaTeX" } }).run()}><Code2 className="size-4" /> {t("LaTeX-Block")}</MenuItem>
          {st.inTable && (
            <>
              <MenuSeparator />
              <MenuItem onSelect={() => c().addRowAfter().run()}>{t("Zeile darunter")}</MenuItem>
              <MenuItem onSelect={() => c().addColumnAfter().run()}>{t("Spalte rechts")}</MenuItem>
              <MenuItem onSelect={() => c().deleteRow().run()}>{t("Zeile löschen")}</MenuItem>
              <MenuItem onSelect={() => c().deleteColumn().run()}>{t("Spalte löschen")}</MenuItem>
              <MenuItem danger onSelect={() => c().deleteTable().run()}>{t("Tabelle löschen")}</MenuItem>
            </>
          )}
        </MenuContent>
      </Menu>
      <Menu>
        <MenuTrigger asChild>
          <button type="button" className="flex h-8 items-center gap-1 rounded-md px-2 text-[0.857rem] text-muted hover:bg-hover hover:text-fg" aria-label={t("Block und Abschnitt")}>
            <Rows3 className="size-4" /> {t("Struktur")} <ChevronDown className="size-3.5" />
          </button>
        </MenuTrigger>
        <MenuContent align="start" keepFocus>
          <MenuItem onSelect={() => moveBlocks(editor, "block", -1)}><ChevronUp className="size-4" /> {t("Block/Station nach oben")}</MenuItem>
          <MenuItem onSelect={() => moveBlocks(editor, "block", 1)}><ChevronDown className="size-4" /> {t("Block/Station nach unten")}</MenuItem>
          <MenuItem onSelect={() => duplicateBlocks(editor, "block")}><Copy className="size-4" /> {t("Block/Station duplizieren")}</MenuItem>
          <MenuItem danger onSelect={() => deleteBlocks(editor, "block")}><Trash2 className="size-4" /> {t("Block/Station löschen")}</MenuItem>
          <MenuSeparator />
          <MenuItem onSelect={() => moveBlocks(editor, "section", -1)}><ChevronUp className="size-4" /> {t("Abschnitt nach oben")}</MenuItem>
          <MenuItem onSelect={() => moveBlocks(editor, "section", 1)}><ChevronDown className="size-4" /> {t("Abschnitt nach unten")}</MenuItem>
          <MenuItem onSelect={() => duplicateBlocks(editor, "section")}><Copy className="size-4" /> {t("Abschnitt duplizieren")}</MenuItem>
          <MenuItem danger onSelect={() => deleteBlocks(editor, "section")}><Trash2 className="size-4" /> {t("Abschnitt löschen")}</MenuItem>
        </MenuContent>
      </Menu>
      <div className="ml-auto flex items-center gap-0.5">
        <TB label={t("Suchen und Ersetzen")} shortcut="Strg+F" onClick={() => window.dispatchEvent(new Event(OPEN_SEARCH))}><Search /></TB>
        <TB label={t("Verkleinern")} onClick={() => onZoom(Math.max(0.5, +(zoom - 0.1).toFixed(2)))}><ZoomOut /></TB>
        <button type="button" className="w-12 text-center text-[0.786rem] text-muted hover:text-fg" onClick={() => onZoom(1)} aria-label={t("Zoom zurücksetzen")}>{Math.round(zoom * 100)} %</button>
        <TB label={t("Vergrößern")} onClick={() => onZoom(Math.min(2, +(zoom + 0.1).toFixed(2)))}><ZoomIn /></TB>
      </div>
    </div>
  );
}

// ----------------------------------------------------------------------------- Suchen/Ersetzen

const OPEN_SEARCH = "careeros-open-search";

export function SearchBar({ editor }: { editor: Editor }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [replacement, setReplacement] = useState("");
  const [cs, setCs] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const info = useEditorState({ editor, selector: ({ editor: e }) => {
    const st = searchKey.getState(e.state);
    return { count: st?.matches.length ?? 0, index: st?.index ?? -1 };
  } });

  useEffect(() => {
    const show = () => {
      setOpen(true);
      const sel = editor.state.doc.textBetween(editor.state.selection.from, editor.state.selection.to, " ");
      if (sel && sel.length < 80) setQuery(sel);
      setTimeout(() => input.current?.select(), 0);
    };
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && (e.key === "f" || e.key === "h")) {
        e.preventDefault();
        show();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener(OPEN_SEARCH, show);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener(OPEN_SEARCH, show);
    };
  }, [editor]);

  useEffect(() => {
    if (open) editor.commands.setSearch(query, cs);
  }, [query, cs, open, editor]);

  const close = () => {
    setOpen(false);
    editor.commands.setSearch("");
    editor.commands.focus();
  };
  const memoLabel = useMemo(() => (query ? (info.count ? t("{i} von {n}", { i: info.index + 1, n: info.count }) : t("Keine Treffer")) : ""), [query, info]);
  if (!open) return null;
  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-line bg-nav px-3 py-1.5 text-[0.857rem]" role="search">
      <input ref={input} value={query} onChange={(e) => setQuery(e.target.value)} placeholder={t("Suchen")} aria-label={t("Suchen")}
        className="h-7 w-48 rounded-md border border-line bg-bg/60 px-2 outline-none focus:border-primary/70"
        onKeyDown={(e) => {
          if (e.key === "Enter") editor.commands.nextMatch(e.shiftKey ? -1 : 1);
          if (e.key === "Escape") close();
        }} />
      <input value={replacement} onChange={(e) => setReplacement(e.target.value)} placeholder={t("Ersetzen durch")} aria-label={t("Ersetzen durch")}
        className="h-7 w-48 rounded-md border border-line bg-bg/60 px-2 outline-none focus:border-primary/70"
        onKeyDown={(e) => e.key === "Escape" && close()} />
      <label className="flex items-center gap-1 text-muted"><input type="checkbox" checked={cs} onChange={(e) => setCs(e.target.checked)} /> {t("Groß/klein")}</label>
      <span className="w-24 text-subtle" aria-live="polite">{memoLabel}</span>
      <button type="button" className="rounded px-2 py-0.5 hover:bg-hover" onClick={() => editor.commands.nextMatch(-1)}>{tc("search", "Zurück")}</button>
      <button type="button" className="rounded px-2 py-0.5 hover:bg-hover" onClick={() => editor.commands.nextMatch(1)}>{t("Weiter")}</button>
      <button type="button" className="rounded px-2 py-0.5 hover:bg-hover" onClick={() => editor.commands.replaceMatch(replacement)} disabled={!info.count}>{t("Ersetzen")}</button>
      <button type="button" className="rounded px-2 py-0.5 hover:bg-hover" onClick={() => editor.commands.replaceAll(replacement)} disabled={!info.count}>{t("Alle ersetzen")}</button>
      <button type="button" className="ml-auto rounded px-2 py-0.5 text-muted hover:bg-hover" onClick={close}>{t("Schließen")}</button>
    </div>
  );
}
