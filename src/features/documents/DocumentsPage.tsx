import { lazy, Suspense, useMemo, useState } from "react";
import { FileArchive, FilePlus2, FileText, FileUp, Star } from "lucide-react";
import { Badge, Button, Card, ConfirmDeleteButton, Dialog, EmptyState, Field, Input, Select, Spinner, Tabs, Textarea } from "@/components/ui";
import { api } from "@/lib/api";
import { mutate, useApp } from "@/store";
import { useData } from "@/lib/useData";
import { fmtDateTime } from "@/lib/domain/format";
import type { ApplicationOverview, DocumentKind, DocumentRow, TemplateRecord } from "@/lib/types";
import { t, tc } from "@/lib/i18n";
import { KIND_LABEL, kindLabel, parseModel, type DocModel, type PmNode } from "./model";
import { newModel, type ProfileData } from "./fromProfile";
import { BUILTIN_TEMPLATES, CV_CLASSIC, LETTER_CLASSIC, suggestMapping, templateLabel, type Mapping } from "./templates";
import { parseBlocks, splitSource } from "./latex";

import { BundlesView } from "./Bundles";

const DocumentStudio = lazy(() => import("./DocumentStudio").then((m) => ({ default: m.DocumentStudio })));

export async function loadProfileData(): Promise<ProfileData> {
  const [profile, education, experience, projects, certificates, skills, languages] = await Promise.all([
    api.get("profile", 1),
    api.list("education"),
    api.list("experience"),
    api.list("project"),
    api.list("certificate"),
    api.list("skill"),
    api.list("language"),
  ]);
  return { profile, education, experience, projects, certificates, skills, languages };
}

/** Kopiert ein Dokument für eine Bewerbung (Briefe: Empfänger/Betreff aus der Bewerbung). */
export async function copyForApplication(source: DocumentRow, app: ApplicationOverview, lang?: "de" | "en"): Promise<DocumentRow> {
  const m = parseModel(source.model);
  let model = source.model;
  if (m && (source.kind === "cover_letter" || source.kind === "motivation")) {
    const l = lang ?? (m.meta.language === "en" ? "en" : "de");
    const subj = l === "de" ? "Bewerbung als" : "Application for the position of";
    const next: DocModel = {
      ...m,
      meta: { ...m.meta, recipient: m.meta.recipient?.trim() ? m.meta.recipient : app.company_name, subject: `${subj} ${app.position}` },
    };
    model = JSON.stringify(next);
  }
  const doc = await api.create("document", {
    title: `${KIND_LABEL[source.kind]} – ${app.company_name}`,
    kind: source.kind,
    application_id: app.id,
    is_master: false,
    parent_id: source.id,
    mode: source.mode,
    model,
    latex_source: source.latex_source,
    trusted: source.trusted,
  });
  // Foto/Dateien mitkopieren
  for (const a of await api.documentAssets(source.id)) {
    await api.documentAssetPut(doc.id, a.name, new Uint8Array(await api.documentAssetGet(a.id)));
  }
  return doc;
}

export function DocumentsPage() {
  const documentId = useApp((s) => s.documentId);
  const openDocument = useApp((s) => s.openDocument);
  if (documentId != null) {
    return (
      <Suspense fallback={<div className="flex h-full items-center justify-center"><Spinner /></div>}>
        <DocumentStudio key={documentId} id={documentId} onBack={() => openDocument(null)} />
      </Suspense>
    );
  }
  return <DocumentList />;
}

/** Schlanker Modus: nur Bewerbungsmappen (eigene PDFs zusammenfügen), kein Dokumenterstellen. */
function SlimBundles() {
  const bundleFor = useApp((s) => s.bundleFor);
  const { data: docs } = useData(() => api.list("document"), []);
  const { data: apps } = useData(() => api.applicationOverview(true), []);
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex max-w-[1200px] flex-col gap-5 p-6" data-testid="slim-bundles">
        <div>
          <h1 className="text-[1.5rem] font-semibold">{t("Bewerbungsmappen")}</h1>
          <p className="text-[0.857rem] text-muted">{t("Eigene PDFs (Anschreiben, Lebenslauf, Zeugnisse) hochladen und je Bewerbung zu einer Mappe zusammenfügen.")}</p>
        </div>
        <BundlesView apps={apps ?? []} docs={docs ?? []} initialApplication={bundleFor} />
      </div>
    </div>
  );
}

type Filter = "all" | "master" | "applications" | "bundles";

function DocumentList() {
  const slim = useApp((s) => s.slim);
  return slim ? <SlimBundles /> : <FullDocumentList />;
}

function FullDocumentList() {
  const openDocument = useApp((s) => s.openDocument);
  const docTab = useApp((s) => s.docTab);
  const bundleFor = useApp((s) => s.bundleFor);
  const [filter, setFilterState] = useState<Filter>(docTab === "bundles" ? "bundles" : "all");
  const setFilter = (f: Filter) => {
    setFilterState(f);
    useApp.setState({ docTab: f === "bundles" ? "bundles" : "documents", bundleFor: null });
  };
  const [newOpen, setNewOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const { data: docs, loading } = useData(() => api.list("document"), []);
  const { data: apps } = useData(() => api.applicationOverview(true), []);
  const { data: templates } = useData(() => api.list("template"), []);
  const appById = useMemo(() => new Map((apps ?? []).map((a) => [a.id, a])), [apps]);
  const shown = (docs ?? []).filter((d) => (filter === "master" ? d.is_master : filter === "applications" ? d.application_id != null : true));

  const importZip = async () => {
    const doc = await mutate(() => api.documentImportZip("auto"));
    if (doc) {
      useApp.getState().toast("success", t("Als Master importiert ({kind}) – Art oben prüfen und vor dem Kompilieren freigeben", { kind: kindLabel(doc.kind) }));
      openDocument(doc.id);
    }
  };

  return (
    <div className="h-full overflow-y-auto">
    <div className="mx-auto flex max-w-[1200px] flex-col gap-5 p-6">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[1.5rem] font-semibold">Document Studio</h1>
          <p className="text-[0.857rem] text-muted">{t("Lebensläufe und Anschreiben visuell bearbeiten, lokal mit LaTeX kompilieren und je Bewerbung anpassen.")}</p>
        </div>
        <div className="ml-auto flex flex-wrap gap-2">
          <Button onClick={() => setImportOpen(true)}><FileUp className="size-4" /> {t("Vorlage importieren")}</Button>
          <Button onClick={() => void importZip()} disabled={api.kind === "preview"}><FileArchive className="size-4" /> {t("LaTeX-Datei / Projekt (.tex, ZIP)")}</Button>
          <Button variant="primary" onClick={() => setNewOpen(true)}><FilePlus2 className="size-4" /> {t("Neues Dokument")}</Button>
        </div>
      </div>
      <Tabs value={filter} onChange={setFilter} items={[{ id: "all", label: t("Alle") }, { id: "master", label: t("Master") }, { id: "applications", label: t("Je Bewerbung") }, { id: "bundles", label: t("Bewerbungsmappen") }]} />
      {filter === "bundles" ? (
        <BundlesView apps={apps ?? []} docs={docs ?? []} initialApplication={bundleFor} />
      ) : loading && !docs ? (
        <Spinner />
      ) : !shown.length ? (
        <EmptyState icon={<FileText />} title={t("Noch keine Dokumente")} action={<Button variant="primary" onClick={() => setNewOpen(true)}><FilePlus2 className="size-4" /> {t("Lebenslauf aus Profil erstellen")}</Button>}>
          {t("Lege einen Master-Lebenslauf aus deinem Profil an. Für jede Bewerbung entsteht daraus eine eigene Kopie.")}
        </EmptyState>
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
          {shown.map((d) => {
            const app = d.application_id ? appById.get(d.application_id) : undefined;
            return (
              <Card key={d.id} className="group flex flex-col gap-2 p-4">
                <button type="button" className="flex flex-col gap-1 text-left" onClick={() => openDocument(d.id)}>
                  <span className="flex items-center gap-2 font-medium">
                    {d.is_master ? <Star className="size-4 text-warning" /> : <FileText className="size-4 text-subtle" />}
                    <span className="truncate">{d.title}</span>
                  </span>
                  <span className="text-[0.786rem] text-muted">{app ? `${app.company_name} · ${app.position}` : d.is_master ? t("Master-Dokument") : t("Ohne Bewerbung")}</span>
                </button>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge>{kindLabel(d.kind)}</Badge>
                  {d.mode === "latex" && <Badge color="var(--c-ai)">{t("LaTeX-Projekt")}</Badge>}
                  {!d.trusted && <Badge color="var(--c-warning)">{t("Freigabe nötig")}</Badge>}
                  {d.last_compile_ok === true && <Badge color="var(--c-success)">PDF</Badge>}
                  {d.last_compile_ok === false && <Badge color="var(--c-danger)">{tc("status", "Fehler")}</Badge>}
                </div>
                <div className="mt-auto flex items-center justify-between text-[0.714rem] text-subtle">
                  <span>{t("Geändert {d}", { d: fmtDateTime(d.updated_at) })}</span>
                  <ConfirmDeleteButton onConfirm={() => void mutate(() => api.remove("document", d.id), t("Dokument gelöscht"))} label={t("Löschen")} />
                </div>
              </Card>
            );
          })}
        </div>
      )}
      <NewDocumentDialog open={newOpen} onOpenChange={setNewOpen} templates={templates ?? []} apps={apps ?? []} masters={(docs ?? []).filter((d) => d.is_master)} />
      <ImportTemplateDialog open={importOpen} onOpenChange={setImportOpen} />
    </div>
    </div>
  );
}

// ----------------------------------------------------------------------------- Neues Dokument

export function NewDocumentDialog({ open, onOpenChange, templates, apps, masters, fixedApplication }: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  templates: TemplateRecord[];
  apps: ApplicationOverview[];
  masters: DocumentRow[];
  fixedApplication?: ApplicationOverview;
}) {
  const openDocument = useApp((s) => s.openDocument);
  const [kind, setKind] = useState<DocumentKind>("cv");
  const [source, setSource] = useState<string>("profile"); // profile | empty | master:<id>
  const [templateId, setTemplateId] = useState<string>("");
  const [appId, setAppId] = useState<string>(fixedApplication ? String(fixedApplication.id) : "");
  const [lang, setLang] = useState<"de" | "en">("de");
  const [busy, setBusy] = useState(false);
  const app = fixedApplication ?? apps.find((a) => String(a.id) === appId);
  const kindMasters = masters.filter((m) => m.kind === kind);
  const tplOptions = [
    ...BUILTIN_TEMPLATES.filter((x) => x.kinds.includes(kind)).map((x) => ({ id: x.id, name: templateLabel(x) })),
    ...templates.filter((x) => x.kind === "any" || x.kind === kind).map((x) => ({ id: `tpl:${x.id}`, name: t("{name} (importiert)", { name: x.name }) })),
  ];
  const tplValue = tplOptions.some((x) => x.id === templateId) ? templateId : tplOptions[0]?.id ?? CV_CLASSIC.id;

  const create = async () => {
    setBusy(true);
    try {
      let doc: DocumentRow;
      if (source.startsWith("master:")) {
        const master = masters.find((m) => `master:${m.id}` === source)!;
        doc = app ? await copyForApplication(master, app, lang) : await api.create("document", {
          title: `${master.title} (Kopie)`, kind: master.kind, is_master: false, parent_id: master.id, mode: master.mode,
          model: master.model, latex_source: master.latex_source, trusted: master.trusted,
        });
      } else {
        const data = source === "profile" ? await loadProfileData() : null;
        const model = newModel(kind, data, lang, app?.company_name, app?.position);
        let trusted = true;
        if (tplValue.startsWith("tpl:")) {
          const row = templates.find((x) => `tpl:${x.id}` === tplValue);
          model.template = tplValue;
          if (row) {
            model.settings.engine = row.engine;
            // Beispielinhalt der Vorlage übernehmen, falls vorhanden
            const sample = parseTemplateSample(row);
            if (sample && source === "empty") model.content = sample;
            trusted = false;
          }
        } else if (tplValue === LETTER_CLASSIC.id || tplValue === CV_CLASSIC.id) model.template = tplValue;
        const isMaster = !app;
        doc = await api.create("document", {
          title: app ? `${KIND_LABEL[kind]} – ${app.company_name}` : `${KIND_LABEL[kind]} (Master${lang === "en" ? ", EN" : ""})`,
          kind,
          application_id: app?.id ?? null,
          is_master: isMaster,
          mode: "visual",
          model: JSON.stringify(model),
          latex_source: "",
          trusted,
        });
      }
      useApp.getState().invalidate();
      onOpenChange(false);
      openDocument(doc.id);
    } catch (e) {
      useApp.getState().toast("error", e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title={t("Neues Dokument")} description={t("Inhalte werden nur aus deinem Profil übernommen – nichts wird erfunden.")}
      footer={<><Button onClick={() => onOpenChange(false)}>{t("Abbrechen")}</Button><Button variant="primary" onClick={() => void create()} loading={busy}>{t("Erstellen")}</Button></>}>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label={t("Dokumenttyp")}>
          {(id) => (
            <Select id={id} value={kind} onChange={(e) => { setKind(e.target.value as DocumentKind); setSource("profile"); }}>
              {(Object.keys(KIND_LABEL) as DocumentKind[]).map((k) => <option key={k} value={k}>{kindLabel(k)}</option>)}
            </Select>
          )}
        </Field>
        <Field label={t("Sprache")}>
          {(id) => (
            <Select id={id} value={lang} onChange={(e) => setLang(e.target.value as "de" | "en")}>
              <option value="de">{t("Deutsch")}</option>
              <option value="en">{t("Englisch")}</option>
            </Select>
          )}
        </Field>
        <Field label={t("Inhalt")} className="sm:col-span-2">
          {(id) => (
            <Select id={id} value={source} onChange={(e) => setSource(e.target.value)}>
              <option value="profile">{kind === "cv" || kind === "project_profile" ? t("Aus Master-Profil erzeugen") : t("Kopfdaten aus Profil, Text leer")}</option>
              <option value="empty">{t("Leer (nur Vorlage)")}</option>
              {kindMasters.map((m) => <option key={m.id} value={`master:${m.id}`}>{t("Kopie von „{title}“", { title: m.title })}</option>)}
            </Select>
          )}
        </Field>
        {!source.startsWith("master:") && (
          <Field label={t("Vorlage")} className="sm:col-span-2">
            {(id) => (
              <Select id={id} value={tplValue} onChange={(e) => setTemplateId(e.target.value)}>
                {tplOptions.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
              </Select>
            )}
          </Field>
        )}
        {!fixedApplication && (
          <Field label={t("Bewerbung")} hint={t("Ohne Bewerbung wird das Dokument als Master-Vorlage angelegt.")} className="sm:col-span-2">
            {(id) => (
              <Select id={id} value={appId} onChange={(e) => setAppId(e.target.value)}>
                <option value="">{t("– Master-Dokument –")}</option>
                {apps.filter((a) => !a.archived).map((a) => <option key={a.id} value={a.id}>{a.company_name} · {a.position}</option>)}
              </Select>
            )}
          </Field>
        )}
      </div>
    </Dialog>
  );
}

function parseTemplateSample(row: TemplateRecord) {
  try {
    const m = JSON.parse(row.mapping) as Mapping & { sample?: string };
    if (!m.sample) return null;
    const blocks = parseBlocks(m.sample, { mapping: m, head: "", foot: "" });
    return blocks.length ? ({ type: "doc", content: blocks } as PmNode) : null;
  } catch {
    return null;
  }
}

// ----------------------------------------------------------------------------- Vorlagenimport

function ImportTemplateDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [file, setFile] = useState<{ name: string; content: string } | null>(null);
  const [name, setName] = useState("");
  const [kind, setKind] = useState<DocumentKind | "any">("cv");
  const [engine, setEngine] = useState<"pdflatex" | "xelatex" | "lualatex">("pdflatex");
  const [mapping, setMapping] = useState<Mapping>({ section: "", subsection: "", entry: "" });
  const [pasted, setPasted] = useState("");
  const parsed = useMemo(() => (file ? splitSource(file.content) : null), [file]);

  const load = (f: { name: string; content: string }) => {
    setFile(f);
    setName(f.name.replace(/\.tex$/i, ""));
    const s = splitSource(f.content);
    if (s) {
      setMapping(suggestMapping(s.preamble));
      setEngine(/\\usepackage(\[[^\]]*\])?\{fontspec\}/.test(s.preamble) ? "xelatex" : "pdflatex");
    }
  };

  const pick = async () => {
    try {
      const f = await api.documentOpenTex();
      if (f) load(f);
    } catch (e) {
      useApp.getState().toast("error", String((e as { message?: string }).message ?? e));
    }
  };

  const save = async () => {
    if (!parsed) return;
    const tpl = await mutate(
      () => api.create("template", { name: name.trim() || "Importierte Vorlage", kind, engine, preamble: parsed.preamble, mapping: JSON.stringify({ ...mapping, sample: parsed.body }), notes: `Importiert aus ${file?.name ?? "Text"}` }),
      t("Vorlage gespeichert – sie wird vor der ersten Kompilierung zur Freigabe angezeigt"),
    );
    if (tpl) {
      onOpenChange(false);
      setFile(null);
      setPasted("");
    }
  };

  const preview = useMemo(() => {
    if (!parsed) return null;
    const blocks = parseBlocks(parsed.body, { mapping, head: "", foot: "" });
    const count = (type: string) => blocks.filter((b) => b.type === type).length;
    return { sections: count("heading"), entries: count("cvEntry"), raw: count("rawLatex") + blocks.filter((b) => b.content?.some((c) => c.type === "rawInline")).length, paragraphs: count("paragraph") };
  }, [parsed, mapping]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title={t("LaTeX-Vorlage importieren")} className="w-[min(760px,94vw)]"
      description={t("Die Präambel bleibt unverändert erhalten. Lege fest, welche Makros Abschnitte und Stationen darstellen.")}
      footer={<><Button onClick={() => onOpenChange(false)}>{t("Abbrechen")}</Button><Button variant="primary" onClick={() => void save()} disabled={!parsed}>{t("Vorlage speichern")}</Button></>}>
      <div className="flex flex-col gap-4">
        {!file ? (
          <div className="flex flex-col gap-3">
            <Button onClick={() => void pick()} disabled={api.kind === "preview"}><FileUp className="size-4" /> {t(".tex-Datei auswählen")}</Button>
            <Field label={t("… oder Quelltext einfügen")}>
              {(id) => <Textarea id={id} rows={8} value={pasted} onChange={(e) => setPasted(e.target.value)} placeholder={"\\documentclass{article}\n…\n\\begin{document}\n…\n\\end{document}"} className="font-mono text-[0.786rem]" />}
            </Field>
            <Button onClick={() => load({ name: "Eingefügte Vorlage.tex", content: pasted })} disabled={!pasted.includes("\\begin{document}")}>{t("Übernehmen")}</Button>
          </div>
        ) : !parsed ? (
          <p className="text-danger">{t("In der Datei wurde kein \\begin{document} … \\end{document} gefunden.")}</p>
        ) : (
          <>
            <div className="grid gap-3 sm:grid-cols-3">
              <Field label={t("Name")}>{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</Field>
              <Field label={t("Für")}>
                {(id) => (
                  <Select id={id} value={kind} onChange={(e) => setKind(e.target.value as DocumentKind | "any")}>
                    <option value="any">{t("Alle Dokumenttypen")}</option>
                    {(Object.keys(KIND_LABEL) as DocumentKind[]).map((k) => <option key={k} value={k}>{kindLabel(k)}</option>)}
                  </Select>
                )}
              </Field>
              <Field label={t("Compiler")}>
                {(id) => (
                  <Select id={id} value={engine} onChange={(e) => setEngine(e.target.value as typeof engine)}>
                    <option value="pdflatex">pdflatex</option><option value="xelatex">xelatex</option><option value="lualatex">lualatex</option>
                  </Select>
                )}
              </Field>
            </div>
            <div className="grid gap-3 sm:grid-cols-3">
              <Field label={t("Abschnitt-Makro")} hint={t("z. B. section* oder cvsection")}>{(id) => <Input id={id} value={mapping.section} onChange={(e) => setMapping({ ...mapping, section: e.target.value.replace(/^\\/, "") })} className="font-mono" />}</Field>
              <Field label={t("Unterabschnitt-Makro")}>{(id) => <Input id={id} value={mapping.subsection} onChange={(e) => setMapping({ ...mapping, subsection: e.target.value.replace(/^\\/, "") })} className="font-mono" />}</Field>
              <Field label={t("Station (Muster)")} hint={t("Platzhalter: {date} {title} {meta} {body}, leere {} für ungenutzte Argumente")}>
                {(id) => <Input id={id} value={mapping.entry} onChange={(e) => setMapping({ ...mapping, entry: e.target.value })} className="font-mono" />}
              </Field>
            </div>
            {preview && (
              <p className="text-[0.857rem] text-muted">
                {t("Erkannt: {s} Abschnitte, {e} Stationen, {p} Absätze, {r} unveränderte LaTeX-Teile (bleiben erhalten).", { s: preview.sections, e: preview.entries, p: preview.paragraphs, r: preview.raw })}
              </p>
            )}
            <details className="text-[0.786rem]">
              <summary className="cursor-pointer text-muted">{t("Präambel ansehen ({n} Zeilen)", { n: parsed.preamble.split("\n").length })}</summary>
              <pre className="mt-2 max-h-60 overflow-auto rounded-lg border border-line bg-bg/60 p-2 font-mono">{parsed.preamble}</pre>
            </details>
            <p className="text-[0.786rem] text-subtle">
              {t("Sicherheit: Dokumente mit importierten Vorlagen werden erst nach ausdrücklicher Freigabe kompiliert; Shell-Escape ist immer aus.")}
            </p>
          </>
        )}
      </div>
    </Dialog>
  );
}
