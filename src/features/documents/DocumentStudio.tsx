import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Editor } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";
import {
  AlertTriangle, ArrowLeft, Bot, CheckCircle2, ChevronDown, Download, FileCode2, FileDown, Hammer, Loader2, ShieldCheck, Square, Star, XCircle,
} from "lucide-react";
import { Badge, Button, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select, Spinner, Tabs, Tooltip, cn } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import type { AssetInfo, CompileResult, DocumentRow, DocumentVersion, Profile, TemplateRecord } from "@/lib/types";
import { t } from "@/lib/i18n";
import { exportFileName, kindLabel, parseModel, type DocKind, type DocModel, type DocSettings, type PmNode } from "./model";
import { findTemplate, templateLabel, type TemplateRow } from "./templates";
import { generateDocument, sourceToModel } from "./latex";
import { VisualEditor } from "./editor/VisualEditor";
import { SourceEditor, type SourceEditorHandle } from "./editor/SourceEditor";
import { PdfView } from "./editor/PdfView";
import { FilesPanel, LayoutPanel, LogPanel, MetaPanel, VersionsPanel } from "./panels";
import { CoverLetterPanel } from "@/features/ai/CoverLetterPanel";
import { AiTextPanel } from "../ai/AiTextPanel";
import { TailorPanel } from "./TailorPanel";
import { ReviewPanel } from "./ReviewPanel";
import type { TailorApplied } from "@/lib/types";

type View = "visual" | "split" | "source" | "pdf";
type Side = "meta" | "layout" | "files" | "versions" | "log" | "ai" | "tailor" | "review" | null;

const AUTOSAVE_MS = 800;
const AUTOCOMPILE_MS = 2500;
const MAX_IMAGE = 5 * 1024 * 1024;

function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}

export function DocumentStudio({ id, onBack }: { id: number; onBack: () => void }) {
  const toast = useApp((s) => s.toast);
  const [row, setRow] = useState<DocumentRow | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [templates, setTemplates] = useState<TemplateRecord[]>([]);
  const [model, setModel] = useState<DocModel | null>(null);
  const [latexSource, setLatexSource] = useState(""); // nur im Modus "latex"
  const [view, setView] = useState<View>("visual");
  const [side, setSide] = useState<Side>(null);
  const [zoom, setZoom] = useState(1);
  const [pages, setPages] = useState(1);
  const [assets, setAssets] = useState<AssetInfo[]>([]);
  const [assetUrls, setAssetUrls] = useState<Record<string, string>>({});
  const [engines, setEngines] = useState<string[] | null>(null);
  const [compiling, setCompiling] = useState(false);
  const [result, setResult] = useState<CompileResult | null>(null);
  const [pdf, setPdf] = useState<ArrayBuffer | null>(null);
  const [saveState, setSaveState] = useState<"saved" | "saving" | "dirty" | "error">("saved");
  const [versions, setVersions] = useState<DocumentVersion[]>([]);
  const [company, setCompany] = useState<string | null>(null);
  const [jobText, setJobText] = useState("");
  const [profile, setProfile] = useState<Pick<Profile, "first_name" | "last_name"> | null>(null);
  const [sourceDraft, setSourceDraft] = useState("");
  const [sourceError, setSourceError] = useState<string | null>(null);
  const [activeFile, setActiveFile] = useState<AssetInfo | null>(null);
  const [activeFileText, setActiveFileText] = useState("");
  const editorRef = useRef<Editor | null>(null);
  const sourceRef = useRef<SourceEditorHandle | null>(null);

  const isLatexProject = row?.mode === "latex";
  const tpl = useMemo(() => findTemplate(model?.template ?? "", templates as unknown as TemplateRow[]), [model?.template, templates]);
  const latex = useMemo(() => (isLatexProject ? latexSource : model ? generateDocument(model, tpl) : ""), [isLatexProject, latexSource, model, tpl]);
  const engine = (tpl.engineFixed ?? model?.settings.engine ?? (isLatexProject ? ((row && parseModel(row.model)?.settings.engine) ?? "pdflatex") : "pdflatex")) as DocSettings["engine"];
  const errorLines = useMemo(() => (result?.errors ?? []).map((e) => e.line ?? 0).filter(Boolean), [result]);
  const canCompile = !!engines?.length && !!row?.trusted;

  // --------------------------------------------------------------------------- Laden
  useEffect(() => {
    let alive = true;
    (async () => {
      const [doc, tpls, files, engs] = await Promise.all([
        api.get("document", id),
        api.list("template"),
        api.documentAssets(id),
        api.latexEngines().catch(() => []),
      ]);
      if (!alive) return;
      setRow(doc);
      setTemplates(tpls);
      setAssets(files);
      setEngines(engs);
      if (doc.mode === "latex") {
        setLatexSource(doc.latex_source);
        setModel(null);
        setView("source");
      } else {
        const m = parseModel(doc.model);
        if (!m) throw new Error(t("Dokumentmodell ist beschädigt oder leer"));
        setModel(m);
      }
      api.list("document_version", { document_id: id }).then((v) => alive && setVersions(v)).catch(() => {});
      api.get("profile", 1).then((p) => alive && setProfile(p)).catch(() => {});
      if (doc.application_id) api.applicationGet(doc.application_id).then((a) => { if (alive) { setCompany(a.company_name); setJobText(a.job_description); } }).catch(() => {});
      if (doc.last_compile_ok) api.latexPdf(id).then((b) => alive && setPdf(b)).catch(() => {});
    })().catch((e) => alive && setLoadError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [id]);

  // Bilder als Objekt-URLs bereitstellen
  useEffect(() => {
    let alive = true;
    const urls: string[] = [];
    (async () => {
      const out: Record<string, string> = {};
      for (const a of assets.filter((x) => x.mime.startsWith("image/"))) {
        const buf = await api.documentAssetGet(a.id);
        const url = URL.createObjectURL(new Blob([buf], { type: a.mime }));
        urls.push(url);
        out[a.name] = url;
      }
      if (alive) setAssetUrls(out);
    })().catch(() => {});
    return () => {
      alive = false;
      urls.forEach((u) => URL.revokeObjectURL(u));
    };
  }, [assets]);
  const assetUrl = useCallback((name: string) => assetUrls[name] ?? null, [assetUrls]);

  // --------------------------------------------------------------------------- Auto-Save
  const pending = useRef<Record<string, unknown> | null>(null);
  const flush = useCallback(async () => {
    const data = pending.current;
    if (!data) return;
    pending.current = null;
    setSaveState("saving");
    try {
      const r = await api.update("document", id, data);
      setRow((old) => (old ? { ...old, updated_at: r.updated_at } : old));
      setSaveState(pending.current ? "dirty" : "saved");
      useApp.getState().invalidate();
    } catch (e) {
      setSaveState("error");
      toast("error", t("Speichern fehlgeschlagen: {error}", { error: errorMessage(e) }));
    }
  }, [id, toast]);
  const firstSave = useRef(true);
  useEffect(() => {
    if (!row) return;
    if (firstSave.current) {
      firstSave.current = false;
      return;
    }
    pending.current = isLatexProject ? { latex_source: latexSource } : { model: JSON.stringify(model), latex_source: latex };
    setSaveState("dirty");
    const timer = setTimeout(() => void flush(), AUTOSAVE_MS);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [model, latexSource]);
  // Beim Verlassen ausstehende Änderungen sofort speichern
  useEffect(() => () => void flush(), [flush]);
  const back = async () => {
    await flush();
    onBack();
  };

  // --------------------------------------------------------------------------- Kompilieren
  const compile = useCallback(async () => {
    if (!row || !canCompile) return;
    setCompiling(true);
    try {
      const r = await api.latexCompile(id, latex, engine);
      if (r.cancelled) return;
      setResult(r);
      setRow((old) => (old ? { ...old, last_compile_ok: r.ok } : old));
      if (r.ok) setPdf(await api.latexPdf(id));
      else setSide((s) => s ?? "log");
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setCompiling(false);
    }
  }, [row, canCompile, id, latex, engine, toast]);

  const autoCompile = (view === "split" || view === "pdf") && canCompile;
  useEffect(() => {
    if (!autoCompile || !latex) return;
    const timer = setTimeout(() => void compile(), AUTOCOMPILE_MS);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [latex, autoCompile]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
        e.preventDefault();
        void compile();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [compile]);

  // --------------------------------------------------------------------------- Source-Modus
  const enterView = (v: View) => {
    if (v === "source" && !isLatexProject) {
      setSourceDraft(latex);
      setSourceError(null);
    }
    if (view === "source" && v !== "source" && sourceError) {
      toast("error", t("Der Quelltext enthält einen Fehler und wurde nicht übernommen."));
      return;
    }
    setView(v);
  };

  useEffect(() => {
    if (view !== "source" || isLatexProject || !model || sourceDraft === latex) return;
    const timer = setTimeout(() => {
      try {
        setModel(sourceToModel(sourceDraft, model, tpl));
        setSourceError(null);
      } catch (e) {
        setSourceError(errorMessage(e));
      }
    }, 600);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sourceDraft]);

  const openProjectFile = async (a: AssetInfo | null) => {
    setActiveFile(a);
    if (a) setActiveFileText(new TextDecoder().decode(await api.documentAssetGet(a.id)));
  };
  useEffect(() => {
    if (!activeFile) return;
    const timer = setTimeout(() => {
      api.documentAssetPut(id, activeFile.name, new TextEncoder().encode(activeFileText)).catch((e) => toast("error", errorMessage(e)));
    }, AUTOSAVE_MS);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeFileText]);

  // --------------------------------------------------------------------------- Aktionen
  const patchModel = (fn: (m: DocModel) => DocModel) => setModel((m) => (m ? fn(m) : m));
  const setMeta = (k: string, v: string) => patchModel((m) => ({ ...m, meta: { ...m.meta, [k]: v } }));
  const setSettings = (p: Partial<DocSettings>) => patchModel((m) => ({ ...m, settings: { ...m.settings, ...p } }));
  const setContent = useCallback((content: PmNode) => setModel((m) => (m ? { ...m, content } : m)), []);

  const uploadImage = async (kind: "photo" | "image") => {
    const file = await pickFile("image/png,image/jpeg");
    if (!file) return;
    if (file.size > MAX_IMAGE) return toast("error", t("Bild ist zu groß (max. 5 MB)"));
    const ext = file.type === "image/png" ? "png" : "jpg";
    // LaTeX-Projekt: Dateiname bleibt (z. B. foto.png aus \includegraphics{foto.png}); nur unkritische Zeichen
    const own = file.name.replace(/\.(png|jpe?g)$/i, "").replace(/[^A-Za-z0-9_-]/g, "_").slice(0, 60);
    const name = kind === "photo" ? `foto.${ext}` : isLatexProject && own ? `${own}.${ext}` : `bild-${Date.now().toString(36)}.${ext}`;
    try {
      const info = await api.documentAssetPut(id, name, new Uint8Array(await file.arrayBuffer()));
      setAssets((a) => [...a.filter((x) => x.name !== info.name), info].sort((x, y) => x.name.localeCompare(y.name)));
      if (kind === "photo") {
        const old = model?.settings.photo;
        setSettings({ photo: name });
        const stale = assets.find((a) => a.name === old && old !== name);
        if (stale) void api.documentAssetDelete(stale.id);
      } else if (isLatexProject) toast("success", t("Als „{name}“ gespeichert – im Quelltext so einbinden", { name }));
      else editorRef.current?.chain().focus().insertContent({ type: "docImage", attrs: { src: name, width: 40 } }).run();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const deleteAsset = async (a: AssetInfo) => {
    await api.documentAssetDelete(a.id).catch((e) => toast("error", errorMessage(e)));
    setAssets((list) => list.filter((x) => x.id !== a.id));
    if (model?.settings.photo === a.name) setSettings({ photo: null });
  };

  const saveVersion = async (label: string) => {
    try {
      const v = await api.create("document_version", {
        document_id: id,
        label: label || "Manuell gespeichert",
        model: isLatexProject ? "{}" : JSON.stringify(model),
        latex,
      });
      setVersions((vs) => [v, ...vs]);
      return v;
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const restoreVersion = async (v: DocumentVersion) => {
    await saveVersion("Automatisch vor Wiederherstellung");
    if (isLatexProject) setLatexSource(v.latex);
    else {
      const m = parseModel(v.model);
      if (m) setModel(m);
      else if (model) setModel(sourceToModel(v.latex, model, tpl));
    }
    toast("success", t("Version wiederhergestellt"));
  };

  /** Zitat eines Prüfhinweises im visuellen Editor markieren. */
  const selectQuote = (quote: string) => {
    const ed = editorRef.current;
    if (!ed || ed.isDestroyed) return;
    const q = quote.trim().toLowerCase();
    let hit: { from: number; to: number } | null = null;
    ed.state.doc.descendants((node, pos) => {
      if (hit || !node.isTextblock) return !hit;
      const i = node.textContent.toLowerCase().indexOf(q);
      if (i >= 0) hit = { from: pos + 1 + i, to: pos + 1 + i + q.length };
      return false;
    });
    if (hit) ed.chain().focus().setTextSelection(hit).scrollIntoView().run();
    else toast("info", t("Stelle im Editor nicht gefunden (z. B. in den Kopfdaten)"));
  };

  const applyTailored = (r: TailorApplied) => {
    if (isLatexProject) setLatexSource(r.latex_source);
    else {
      const m = parseModel(r.model);
      if (m) setModel(m);
    }
    setRow((old) => (old ? { ...old, updated_at: r.updated_at } : old));
    api.list("document_version", { document_id: id }).then(setVersions).catch(() => {});
  };

  const fileBase = exportFileName(row?.kind ?? "cv", company, profile?.first_name ?? "", profile?.last_name ?? "");
  const exportPdf = async () => {
    try {
      const path = await api.documentExportPdf(id, `${fileBase}.pdf`);
      if (path) {
        toast("success", t("PDF gespeichert: {path}", { path }));
        void saveVersion(`PDF-Export ${new Date().toLocaleDateString("de-DE")}`);
      }
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const exportLatex = async () => {
    try {
      const path = await api.documentExportLatex(id, fileBase, latex);
      if (path) toast("success", t("LaTeX gespeichert: {path}", { path }));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const trust = async () => {
    try {
      await api.update("document", id, { trusted: true });
      setRow((r) => (r ? { ...r, trusted: true } : r));
      toast("success", t("Projekt zur Kompilierung freigegeben"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const renameTitle = async (title: string) => {
    if (!row || !title.trim() || title === row.title) return;
    try {
      const r = await api.update("document", id, { title: title.trim() });
      setRow(r);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  /** Art und Master-Kennzeichen (nur Dokumente ohne Bewerbung – Muster für „An Anzeige anpassen“). */
  const updateRole = async (data: { kind?: DocKind; is_master?: boolean }) => {
    try {
      const r = await api.update("document", id, data);
      setRow(r);
      if (data.is_master !== undefined) toast("success", data.is_master ? t("Als Master gespeichert – wird für neue Bewerbungen kopiert und angepasst") : t("Kein Master mehr"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  // PDF → Editor: Textstelle im Editor markieren
  const pickFromPdf = (line: string, word: string) => {
    const needle = line.trim().slice(0, 60);
    if (view === "source" || isLatexProject) {
      sourceRef.current?.findText(word || needle);
      return;
    }
    const ed = editorRef.current;
    if (!ed) return;
    let found: { from: number; to: number } | null = null;
    const tryFind = (q: string) => {
      if (!q) return;
      ed.state.doc.descendants((node, pos) => {
        if (found || !node.isTextblock) return !found;
        const text = node.textContent;
        const i = text.indexOf(q);
        if (i >= 0) {
          // Position im Textblock auf Dokumentposition abbilden (Textknoten sequenziell)
          let offset = 0;
          node.forEach((child, childOff) => {
            if (found) return;
            const len = child.isText ? child.text!.length : 1;
            if (i >= offset && i < offset + len) {
              const start = pos + 1 + childOff + (i - offset);
              found = { from: start, to: start + q.length };
            }
            offset += len;
          });
        }
        return false;
      });
    };
    tryFind(needle);
    if (!found && word) tryFind(word);
    if (found) {
      const f = found as { from: number; to: number };
      if (view === "pdf") setView("split");
      requestAnimationFrame(() => {
        ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, f.from, Math.min(f.to, ed.state.doc.content.size))).scrollIntoView());
        ed.commands.focus();
      });
    } else toast("info", t("Textstelle im Editor nicht eindeutig gefunden (z. B. Kopfdaten oder Silbentrennung)"));
  };

  // --------------------------------------------------------------------------- Render
  if (loadError) {
    return (
      <div className="p-8">
        <Button variant="ghost" onClick={onBack}><ArrowLeft className="size-4" /> {t("Zurück")}</Button>
        <p className="mt-4 text-danger">{t("Dokument konnte nicht geladen werden: {error}", { error: loadError })}</p>
      </div>
    );
  }
  if (!row || (!model && !isLatexProject)) {
    return <div className="flex h-full items-center justify-center"><Spinner /></div>;
  }

  const viewItems: { id: View; label: React.ReactNode }[] = [
    { id: "visual", label: t("Visuell") },
    { id: "split", label: t("Visuell + PDF") },
    { id: "source", label: "LaTeX" },
    { id: "pdf", label: "PDF" },
  ];
  const sideItems: { id: Exclude<Side, null>; label: string; hidden?: boolean }[] = [
    { id: "meta", label: t("Kopfdaten"), hidden: isLatexProject },
    { id: "layout", label: t("Layout"), hidden: isLatexProject },
    { id: "files", label: t("Dateien") },
    { id: "versions", label: t("Versionen") },
    { id: "log", label: t("Protokoll") },
    // LaTeX-Projekt: nur der Anschreiben-Entwurf (ersetzt den Brieftext), kein Editor-Assistent
    { id: "ai", label: t("KI"), hidden: isLatexProject && !(row && (row.kind === "cover_letter" || row.kind === "motivation") && row.application_id != null) },
    { id: "tailor", label: t("Anzeige"), hidden: row?.application_id == null },
    { id: "review", label: t("Prüfen") },
  ];
  const showEditor = !isLatexProject && (view === "visual" || view === "split");
  const showSource = view === "source" || (isLatexProject && view === "split");
  const showPdf = view === "split" || view === "pdf";

  const pdfPane = (
    <div className="doc-canvas min-h-0 flex-1 overflow-auto py-6" data-testid="pdf-pane">
      {pdf ? (
        <PdfView data={pdf} zoom={zoom} onPickText={pickFromPdf} />
      ) : (
        <div className="mx-auto max-w-sm rounded-xl border border-line bg-card p-6 text-center text-[0.857rem] text-muted">
          {engines === null ? <Spinner /> : !engines.length ? (
            <>
              <AlertTriangle className="mx-auto mb-2 size-6 text-warning" />
              <p className="font-medium text-fg">{t("Kein LaTeX-Compiler gefunden")}</p>
              <p className="mt-1">{t("Installiere MiKTeX (pdfLaTeX/XeLaTeX/LuaLaTeX), um ein exaktes PDF zu erzeugen. Der visuelle Editor funktioniert auch ohne.")}</p>
              {api.kind === "preview" && <p className="mt-2 text-subtle">{t("In der Browser-Vorschau ist keine Kompilierung möglich.")}</p>}
            </>
          ) : !row.trusted ? (
            <p>{t("Projekt noch nicht freigegeben.")}</p>
          ) : (
            <>
              <p>{t("Noch kein PDF vorhanden.")}</p>
              <Button size="sm" className="mt-3" onClick={() => void compile()} loading={compiling}>{t("Jetzt kompilieren")}</Button>
            </>
          )}
        </div>
      )}
    </div>
  );

  return (
    <div className="flex h-full min-h-0 flex-col" data-studio="">
      {/* Kopfzeile */}
      <div className="flex flex-wrap items-center gap-2 border-b border-line bg-nav px-3 py-2">
        <Button variant="ghost" size="icon" onClick={() => void back()} aria-label={t("Zur Dokumentliste")}><ArrowLeft className="size-4" /></Button>
        <input
          key={row.title}
          defaultValue={row.title}
          onBlur={(e) => void renameTitle(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          aria-label={t("Dokumenttitel")}
          className="min-w-0 max-w-[280px] flex-1 rounded-md bg-transparent px-2 py-1 font-semibold outline-none hover:bg-hover focus:bg-bg/60 focus:ring-2 focus:ring-primary/20"
        />
        {row.application_id == null ? (
          <>
            <Select aria-label={t("Dokumentart")} value={row.kind} onChange={(e) => void updateRole({ kind: e.target.value as DocKind })} className="h-7 w-auto py-0 text-[0.786rem]" data-testid="doc-kind">
              {(["cv", "cover_letter", "motivation", "project_profile"] as DocKind[]).map((k) => <option key={k} value={k}>{kindLabel(k)}</option>)}
            </Select>
            <Tooltip content={row.is_master ? t("Master: wird bei „Aus Muster erstellen & anpassen“ für jede Bewerbung kopiert") : t("Als Master verwenden")}>
              <Button size="sm" variant={row.is_master ? "primary" : "ghost"} aria-pressed={row.is_master} data-testid="doc-master" onClick={() => void updateRole({ is_master: !row.is_master })}>
                <Star className="size-3.5" /> {t("Master")}
              </Button>
            </Tooltip>
          </>
        ) : (
          <Badge>{kindLabel(row.kind)}</Badge>
        )}
        {company && <Badge>{company}</Badge>}
        {isLatexProject && <Badge color="var(--c-ai)">{t("LaTeX-Projekt")}</Badge>}
        <SaveIndicator state={saveState} />
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <Tabs value={view} onChange={enterView} items={isLatexProject ? viewItems.filter((v) => v.id !== "visual").map((v) => (v.id === "split" ? { ...v, label: t("LaTeX + PDF") } : v)) : viewItems} />
          {compiling ? (
            <Button size="sm" variant="danger" onClick={() => void api.latexCancel()}><Square className="size-3.5" /> {t("Abbrechen")}</Button>
          ) : (
            <Tooltip content={canCompile ? t("Kompilieren (Strg+Enter)") : !engines?.length ? t("Kein LaTeX-Compiler gefunden") : t("Erst nach Freigabe")}>
              <span>
                <Button size="sm" variant="primary" onClick={() => void compile()} disabled={!canCompile}><Hammer className="size-4" /> {t("Kompilieren")}</Button>
              </span>
            </Tooltip>
          )}
          <CompileBadge result={result} compiling={compiling} />
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm"><Download className="size-4" /> {t("Export")} <ChevronDown className="size-3.5" /></Button>
            </MenuTrigger>
            <MenuContent>
              <MenuItem onSelect={() => void exportPdf()} disabled={!pdf || api.kind === "preview"}><FileDown className="size-4" /> PDF ({fileBase}.pdf)</MenuItem>
              <MenuItem onSelect={() => void exportLatex()} disabled={api.kind === "preview"}><FileCode2 className="size-4" /> {t("LaTeX-Quelltext")}{assets.length ? t(" (ZIP mit Dateien)") : ""}</MenuItem>
              <MenuSeparator />
              <MenuItem disabled={isLatexProject} onSelect={() => { enterView("visual"); setSide("ai"); }}><Bot className="size-4" /> {t("KI-Assistent")}{isLatexProject ? t(" (nur visueller Editor)") : ""}</MenuItem>
            </MenuContent>
          </Menu>
        </div>
      </div>

      {!row.trusted && (
        <div className="flex flex-wrap items-center gap-3 border-b border-warning/40 bg-warning/10 px-4 py-2 text-[0.857rem]">
          <ShieldCheck className="size-4 text-warning" />
          <span>
            {t("Importiertes Projekt: wird erst nach deiner Freigabe kompiliert. Prüfe Quelltext und Dateien. Shell-Escape bleibt immer deaktiviert, Dateizugriffe sind auf das Projektverzeichnis beschränkt.")}
          </span>
          <Button size="sm" className="ml-auto" onClick={() => void trust()}>{t("Freigeben")}</Button>
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        {/* Arbeitsbereich */}
        <div className="flex min-h-0 min-w-0 flex-1">
          {showEditor && model && (
            <div className={cn("flex min-h-0 min-w-0 flex-col", showPdf ? "w-1/2 border-r border-line" : "flex-1")}>
              <VisualEditor
                model={model}
                template={tpl}
                zoom={zoom}
                onZoom={setZoom}
                onChange={setContent}
                onHeaderClick={() => setSide("meta")}
                onInsertImage={() => void uploadImage("image")}
                assetUrl={assetUrl}
                onReady={(e) => (editorRef.current = e)}
                onPages={setPages}
              />
            </div>
          )}
          {showSource && (
            <div className={cn("flex min-h-0 min-w-0 flex-col", showPdf ? "w-1/2 border-r border-line" : "flex-1")}>
              {isLatexProject && activeFile ? (
                <SourceEditor key={`asset-${activeFile.id}`} value={activeFileText} onChange={setActiveFileText} ariaLabel={activeFile.name} />
              ) : isLatexProject ? (
                <SourceEditor key="main" value={latexSource} onChange={setLatexSource} errorLines={errorLines} handleRef={(h) => (sourceRef.current = h)} />
              ) : (
                <>
                  {sourceError && <div className="border-b border-danger/40 bg-danger/10 px-3 py-1.5 text-[0.786rem] text-danger">{t("Nicht übernommen: {error}", { error: sourceError })}</div>}
                  <SourceEditor key="generated" value={sourceDraft} onChange={setSourceDraft} errorLines={errorLines} handleRef={(h) => (sourceRef.current = h)}
                    macros={[tpl.mapping.section, tpl.mapping.subsection].map((m) => m.replace(/^\\/, ""))} />
                  <p className="border-t border-line bg-nav px-3 py-1 text-[0.714rem] text-subtle">
                    {t("Änderungen werden ins visuelle Modell übernommen. Unbekannte Makros bleiben als LaTeX-Blöcke erhalten.")}
                  </p>
                </>
              )}
            </div>
          )}
          {showPdf && pdfPane}
        </div>

        {/* Seitenleiste */}
        <aside className="flex w-[300px] shrink-0 flex-col border-l border-line bg-nav" aria-label={t("Dokumentoptionen")}>
          <div className="flex flex-wrap gap-1 border-b border-line p-2">
            {sideItems.filter((s) => !s.hidden).map((s) => (
              <button key={s.id} type="button" onClick={() => setSide(side === s.id ? null : s.id)} aria-pressed={side === s.id}
                className={cn("rounded-md px-2 py-1 text-[0.786rem]", side === s.id ? "bg-primary/15 text-primary" : "text-muted hover:bg-hover hover:text-fg")}>
                {s.label}
                {s.id === "log" && result && !result.ok && <span className="ml-1 text-danger">●</span>}
              </button>
            ))}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto p-3">
            {side === null && <SideHint pages={pages} isLatexProject={isLatexProject} />}
            {side === "meta" && model && (
              <MetaPanel model={model} template={tpl} onMeta={setMeta} onPhoto={() => void uploadImage("photo")} onRemovePhoto={() => setSettings({ photo: null })} />
            )}
            {side === "layout" && model && (
              <LayoutPanel settings={model.settings} template={tpl} onChange={setSettings} engines={engines ?? []}
                hasOverride={!!model.preambleOverride} onResetOverride={() => patchModel((m) => ({ ...m, preambleOverride: null }))} />
            )}
            {side === "files" && (
              <FilesPanel assets={assets} onUpload={() => void uploadImage("image")} onDelete={(a) => void deleteAsset(a)}
                onOpen={isLatexProject ? (a) => void openProjectFile(a) : undefined} mainActive={isLatexProject && !activeFile} />
            )}
            {side === "versions" && <VersionsPanel versions={versions} currentLatex={latex} onSave={(l) => void saveVersion(l)} onRestore={(v) => void restoreVersion(v)} />}
            {side === "ai" && !isLatexProject && <AiTextPanel getEditor={() => editorRef.current} documentId={row.id} jobText={jobText} />}
            {side === "ai" && (row.kind === "cover_letter" || row.kind === "motivation") && row.application_id != null && (
              <div className="mt-3">
                <CoverLetterPanel getEditor={() => editorRef.current} applicationId={row.application_id}
                  latex={isLatexProject ? { source: latexSource, onReplace: async (next) => { await saveVersion("Vor KI-Brieftext"); setLatexSource(next); } } : undefined} />
              </div>
            )}
            {side === "review" && <ReviewPanel documentId={row.id} beforeLoad={flush} onQuote={showEditor ? selectQuote : undefined} />}
            {side === "tailor" && <TailorPanel documentId={row.id} beforeLoad={flush} onApplied={applyTailored} />}
            {side === "log" && <LogPanel result={result} onGoto={(line) => { if (view !== "source" && !isLatexProject) enterView("source"); setTimeout(() => sourceRef.current?.gotoLine(line), 50); }} />}
          </div>
        </aside>
      </div>

      <div className="flex items-center gap-4 border-t border-line bg-nav px-3 py-1 text-[0.714rem] text-subtle">
        {!isLatexProject && <span>{pages === 1 ? t("1 Seite (Editor)") : t("{n} Seiten (Editor)", { n: pages })}</span>}
        <span>{t("Vorlage: {name}", { name: templateLabel(tpl) })}</span>
        <span>{t("Compiler: {engine}", { engine })}</span>
        <span className="ml-auto flex items-center gap-1"><AlertTriangle className="size-3" /> {t("Die visuelle Ansicht ist eine Annäherung – verbindlich ist das kompilierte PDF.")}</span>
      </div>
    </div>
  );
}

function SaveIndicator({ state }: { state: "saved" | "saving" | "dirty" | "error" }) {
  const map = {
    saved: <span className="text-subtle">{t("Gespeichert")}</span>,
    dirty: <span className="text-subtle">{t("Änderungen …")}</span>,
    saving: <span className="flex items-center gap-1 text-subtle"><Loader2 className="size-3 animate-spin" /> {t("Speichert")}</span>,
    error: <span className="text-danger">{t("Nicht gespeichert")}</span>,
  };
  return <span className="text-[0.786rem]" aria-live="polite" data-testid="save-state" data-state={state}>{map[state]}</span>;
}

function CompileBadge({ result, compiling }: { result: CompileResult | null; compiling: boolean }) {
  if (compiling) return <span className="flex items-center gap-1 text-[0.786rem] text-muted"><Loader2 className="size-3.5 animate-spin" /> {t("Kompiliert …")}</span>;
  if (!result) return null;
  return result.ok ? (
    <span className="flex items-center gap-1 text-[0.786rem] text-success" data-testid="compile-ok"><CheckCircle2 className="size-3.5" /> {t("PDF aktuell")}</span>
  ) : (
    <span className="flex items-center gap-1 text-[0.786rem] text-danger" data-testid="compile-failed">
      <XCircle className="size-3.5" /> {result.timed_out ? t("Zeitüberschreitung") : t("{n} Fehler", { n: result.errors.length || 1 })}
    </span>
  );
}

function SideHint({ pages, isLatexProject }: { pages: number; isLatexProject: boolean }) {
  return (
    <div className="flex flex-col gap-3 text-[0.857rem] text-muted">
      <p className="font-medium text-fg">{t("Tipps")}</p>
      <ul className="list-disc space-y-1.5 pl-4">
        {!isLatexProject && <li>{t("Klicke auf den Kopfbereich, um Name, Kontakt oder Empfänger zu ändern.")}</li>}
        {!isLatexProject && <li>{t("„Einfügen → Station“ legt einen Lebenslauf-Eintrag mit Zeitraum an; „Struktur“ verschiebt, dupliziert oder löscht.")}</li>}
        <li>{t("Strg+Enter kompiliert, Strg+F sucht und ersetzt.")}</li>
        <li>{t("Im PDF-Modus: Doppelklick auf Text springt zur Stelle im Editor.")}</li>
        <li>{t("Alle Änderungen werden automatisch gespeichert; Versionen sichern feste Stände.")}</li>
      </ul>
      {!isLatexProject && pages > 2 && <p className="text-warning">{t("Das Dokument ist im Editor länger als zwei Seiten.")}</p>}
    </div>
  );
}
