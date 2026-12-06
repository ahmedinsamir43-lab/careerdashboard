/** Bewerbungsmappe: Anschreiben, Lebenslauf und Anlagen (z. B. Zeugnisse) zu einer PDF zusammenfügen. */
import { ArrowDown, ArrowUp, Download, Eye, FileStack, FileText, Paperclip, Plus, Sparkles, Upload, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Badge, Button, Card, CardHeader, ConfirmDeleteButton, Dialog, EmptyState, Field, Input, Select, Spinner, cn } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { fmtBytes, fmtDateTime } from "@/lib/domain/format";
import type { ApplicationOverview, AttachmentKind, AttachmentRow, BundleBuild, BundleItem, BundlePart, BundleRow, DocumentRow } from "@/lib/types";
import { t } from "@/lib/i18n";
import { kindLabel } from "./model";
import { PdfView } from "./editor/PdfView";

export const ATTACHMENT_KIND: Record<AttachmentKind, string> = {
  get cover_letter() { return t("Anschreiben (eigene PDF)"); },
  get cv() { return t("Lebenslauf (eigene PDF)"); },
  get reference() { return t("Arbeitszeugnis"); },
  get certificate() { return t("Abschlusszeugnis / Zertifikat"); },
  get transcript() { return t("Notenübersicht"); },
  get other() { return t("Sonstige Anlage"); },
};

const STATUS: Record<BundlePart["status"], { label: string; color: string } | null> = {
  ok: null,
  stale: { get label() { return t("nach Kompilierung geändert"); }, color: "var(--c-warning)" },
  failed: { get label() { return t("letzte Kompilierung fehlgeschlagen"); }, color: "var(--c-warning)" },
  not_compiled: { get label() { return t("noch nicht kompiliert"); }, color: "var(--c-danger)" },
  missing: { get label() { return t("gelöscht"); }, color: "var(--c-danger)" },
};

const MAX_FILE = 20 * 1024 * 1024;

function pickPdfs(): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "application/pdf,.pdf";
    input.multiple = true;
    input.onchange = () => resolve(Array.from(input.files ?? []));
    input.oncancel = () => resolve([]);
    input.click();
  });
}

const key = (i: BundleItem) => `${i.type}:${i.id}`;

function fileNameFor(title: string) {
  return `${title.replace(/[^\p{L}\p{N} ._-]+/gu, "").trim().replace(/\s+/g, "_") || "Bewerbungsmappe"}.pdf`;
}

export function BundlesView({ apps, docs, initialApplication }: { apps: ApplicationOverview[]; docs: DocumentRow[]; initialApplication?: number | null }) {
  const { data: bundles } = useData(() => api.bundleList(), []);
  const { data: attachments } = useData(() => api.attachmentList(), []);
  const [selected, setSelected] = useState<number | null>(null);
  const [newOpen, setNewOpen] = useState(initialApplication != null);
  const appById = useMemo(() => new Map(apps.map((a) => [a.id, a])), [apps]);

  // Erste Mappe (bzw. die der gewünschten Bewerbung) vorauswählen
  useEffect(() => {
    if (!bundles?.length || (selected != null && bundles.some((b) => b.id === selected))) return;
    const pref = initialApplication != null ? bundles.find((b) => b.application_id === initialApplication) : undefined;
    setSelected((pref ?? bundles[0]).id);
    if (pref) setNewOpen(false);
  }, [bundles, selected, initialApplication]);

  const current = bundles?.find((b) => b.id === selected) ?? null;
  return (
    <div className="flex flex-col gap-4" data-testid="bundles">
      <p className="text-[0.857rem] text-muted">
        {t("Anschreiben, Lebenslauf und Zeugnisse in beliebiger Reihenfolge zu einer PDF zusammenfügen – mit Lesezeichen je Teil. Dokumente werden als zuletzt kompiliertes PDF übernommen. Alles geschieht lokal; versendet wird nichts.")}
      </p>
      <div className="grid grid-cols-[260px_1fr] gap-4">
        <div className="flex flex-col gap-2">
          <Button variant="primary" onClick={() => setNewOpen(true)} data-testid="bundle-new"><Plus className="size-4" /> {t("Neue Mappe")}</Button>
          {!bundles ? <Spinner /> : bundles.length === 0 ? <p className="text-[0.786rem] text-subtle">{t("Noch keine Mappe.")}</p> : bundles.map((b) => (
            <button key={b.id} type="button" onClick={() => setSelected(b.id)} data-testid={`bundle-item-${b.id}`}
              className={cn("rounded-xl border px-3 py-2 text-left text-[0.857rem]", b.id === selected ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>
              <span className="block truncate font-medium">{b.title}</span>
              <span className="block truncate text-[0.714rem] text-subtle">
                {b.application_id ? appById.get(b.application_id)?.company_name ?? t("Bewerbung") : t("Ohne Bewerbung")} · {t("{n} Teil(e)", { n: b.items.length })}
                {b.last_built_at ? ` · ${t("{n} S.", { n: b.pages ?? 0 })}` : ""}
              </span>
            </button>
          ))}
        </div>
        {current ? <BundleEditor key={current.id} bundle={current} apps={apps} docs={docs} attachments={attachments ?? []} onDeleted={() => setSelected(null)} />
          : <Card><EmptyState icon={<FileStack />} title={t("Bewerbungsmappe zusammenstellen")}>{t("Lege eine Mappe an – für eine Bewerbung wird die Reihenfolge Anschreiben → Lebenslauf → Zeugnisse vorgeschlagen.")}</EmptyState></Card>}
      </div>
      <AttachmentsCard attachments={attachments} apps={apps} />
      <NewBundleDialog open={newOpen} onOpenChange={setNewOpen} apps={apps} initialApplication={initialApplication ?? null} onCreated={setSelected} />
    </div>
  );
}

function NewBundleDialog({ open, onOpenChange, apps, initialApplication, onCreated }: {
  open: boolean; onOpenChange: (o: boolean) => void; apps: ApplicationOverview[]; initialApplication: number | null; onCreated: (id: number) => void;
}) {
  const [appId, setAppId] = useState<string>(initialApplication != null ? String(initialApplication) : "");
  const [busy, setBusy] = useState(false);
  const app = apps.find((a) => String(a.id) === appId);
  const create = async () => {
    setBusy(true);
    const id = await mutate(async () => {
      const items = app ? await api.bundleSuggest(app.id) : [];
      return api.bundleSave({ applicationId: app?.id ?? null, title: app ? `Bewerbung ${app.company_name}` : "Bewerbungsmappe", items });
    }, t("Mappe angelegt"));
    setBusy(false);
    if (id != null) {
      onCreated(id);
      onOpenChange(false);
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange} title={t("Neue Bewerbungsmappe")}
      description={t("Mit Bewerbung werden deren Dokumente (sonst der Master-Lebenslauf) und passende Anlagen vorgeschlagen. Die Reihenfolge ist danach frei änderbar.")}
      footer={<><Button onClick={() => onOpenChange(false)}>{t("Abbrechen")}</Button><Button variant="primary" loading={busy} onClick={() => void create()} data-testid="bundle-create">{t("Anlegen")}</Button></>}>
      <Field label={t("Bewerbung")}>
        {(id) => (
          <Select id={id} value={appId} onChange={(e) => setAppId(e.target.value)} data-testid="bundle-app">
            <option value="">{t("Ohne Bewerbung (leere Mappe)")}</option>
            {apps.map((a) => <option key={a.id} value={a.id}>{a.company_name} – {a.position}</option>)}
          </Select>
        )}
      </Field>
    </Dialog>
  );
}

function BundleEditor({ bundle, apps, docs, attachments, onDeleted }: {
  bundle: BundleRow; apps: ApplicationOverview[]; docs: DocumentRow[]; attachments: AttachmentRow[]; onDeleted: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const [title, setTitle] = useState(bundle.title);
  const [appId, setAppId] = useState<number | null>(bundle.application_id);
  const [items, setItems] = useState<BundleItem[]>(bundle.items);
  const [adding, setAdding] = useState("");
  const [building, setBuilding] = useState(false);
  const [result, setResult] = useState<BundleBuild | null>(null);
  const [pdf, setPdf] = useState<ArrayBuffer | null>(null);
  const dirty = title !== bundle.title || appId !== bundle.application_id || JSON.stringify(items) !== JSON.stringify(bundle.items);
  const partByKey = useMemo(() => new Map(bundle.parts.map((p) => [key(p), p])), [bundle.parts]);
  const docById = useMemo(() => new Map(docs.map((d) => [d.id, d])), [docs]);
  const attById = useMemo(() => new Map(attachments.map((a) => [a.id, a])), [attachments]);

  // Vorhandene Zusammenstellung anzeigen
  useEffect(() => {
    if (!bundle.last_built_at) return;
    let alive = true;
    api.bundlePdf(bundle.id).then((b) => alive && setPdf(b)).catch(() => {});
    return () => {
      alive = false;
    };
  }, [bundle.id, bundle.last_built_at]);

  const describe = (i: BundleItem): { title: string; sub: string; status: BundlePart["status"] } => {
    const part = partByKey.get(key(i));
    if (i.type === "document") {
      const d = docById.get(i.id);
      const compiled = d?.last_compile_ok != null;
      return { title: d?.title ?? part?.title ?? t("Dokument #{id}", { id: i.id }), sub: d ? kindLabel(d.kind) : "", status: part?.status ?? (compiled ? "ok" : "not_compiled") };
    }
    const a = attById.get(i.id);
    return { title: a?.title ?? part?.title ?? t("Anlage #{id}", { id: i.id }), sub: a ? `${ATTACHMENT_KIND[a.kind]} · ${t("{n} S.", { n: a.pages })}` : "", status: a ? "ok" : "missing" };
  };

  const move = (idx: number, d: -1 | 1) => setItems((xs) => {
    const next = [...xs];
    const j = idx + d;
    if (j < 0 || j >= next.length) return xs;
    [next[idx], next[j]] = [next[j], next[idx]];
    return next;
  });

  const save = async () => mutate(() => api.bundleSave({ id: bundle.id, applicationId: appId, title, items }));

  const build = async () => {
    setBuilding(true);
    try {
      if (dirty) await api.bundleSave({ id: bundle.id, applicationId: appId, title, items });
      const r = await api.bundleBuild(bundle.id);
      setResult(r);
      setPdf(await api.bundlePdf(bundle.id));
      toast("success", t("Mappe zusammengefügt: {n} Seiten", { n: r.pages }));
      useApp.getState().invalidate();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBuilding(false);
    }
  };

  const exportPdf = async () => {
    const path = await mutate(() => api.bundleExport(bundle.id, fileNameFor(title)));
    if (path) toast("success", t("Gespeichert: {path}", { path }));
  };

  const used = new Set(items.map(key));
  const relevantDocs = docs.filter((d) => !used.has(`document:${d.id}`) && (d.application_id === appId || d.is_master || d.application_id == null));
  const freeAtt = attachments.filter((a) => !used.has(`attachment:${a.id}`));
  const builtCurrent = !!bundle.last_built_at && !dirty && bundle.last_built_at >= bundle.updated_at;

  return (
    <Card className="flex flex-col" data-testid="bundle-editor">
      <div className="grid grid-cols-[1fr_260px] gap-3 px-5 pt-4">
        <Field label={t("Titel")}>{(id) => <Input id={id} value={title} maxLength={200} onChange={(e) => setTitle(e.target.value)} data-testid="bundle-title" />}</Field>
        <Field label={t("Bewerbung")}>
          {(id) => (
            <Select id={id} value={appId ?? ""} onChange={(e) => setAppId(e.target.value ? Number(e.target.value) : null)}>
              <option value="">{t("Ohne Bewerbung")}</option>
              {apps.map((a) => <option key={a.id} value={a.id}>{a.company_name} – {a.position}</option>)}
            </Select>
          )}
        </Field>
      </div>
      <div className="px-5 pt-4">
        <p className="mb-2 text-[0.786rem] text-muted">{t("Reihenfolge in der PDF")}</p>
        {items.length === 0 && <p className="rounded-lg bg-hover px-3 py-2 text-[0.786rem] text-subtle">{t("Noch keine Teile – unten hinzufügen.")}</p>}
        <ol className="flex flex-col gap-1.5" data-testid="bundle-parts">
          {items.map((it, idx) => {
            const d = describe(it);
            const st = STATUS[d.status];
            return (
              <li key={key(it)} className="flex items-center gap-2 rounded-xl border border-line px-3 py-2 text-[0.857rem]" data-testid="bundle-part">
                <span className="w-5 text-right text-subtle tabular-nums">{idx + 1}</span>
                {it.type === "document" ? <FileText className="size-4 text-subtle" /> : <Paperclip className="size-4 text-subtle" />}
                <span className="min-w-0 flex-1">
                  <span className="block truncate">{d.title}</span>
                  <span className="block text-[0.714rem] text-subtle">{d.sub}</span>
                </span>
                {st && <Badge color={st.color}>{st.label}</Badge>}
                <Button size="icon" variant="ghost" aria-label={t("Nach oben")} disabled={idx === 0} onClick={() => move(idx, -1)}><ArrowUp className="size-4" /></Button>
                <Button size="icon" variant="ghost" aria-label={t("Nach unten")} disabled={idx === items.length - 1} onClick={() => move(idx, 1)}><ArrowDown className="size-4" /></Button>
                <Button size="icon" variant="ghost" aria-label={t("Entfernen")} onClick={() => setItems((xs) => xs.filter((x) => key(x) !== key(it)))}><X className="size-4" /></Button>
              </li>
            );
          })}
        </ol>
        <div className="mt-2 flex gap-2">
          <Select value={adding} onChange={(e) => setAdding(e.target.value)} aria-label={t("Teil hinzufügen")} data-testid="bundle-add-select" className="flex-1">
            <option value="">{t("Teil hinzufügen …")}</option>
            {relevantDocs.length > 0 && <optgroup label={t("Dokumente")}>{relevantDocs.map((d) => <option key={d.id} value={`document:${d.id}`}>{d.title} ({kindLabel(d.kind)}{d.is_master ? `, ${t("Master")}` : ""})</option>)}</optgroup>}
            {freeAtt.length > 0 && <optgroup label={t("Anlagen")}>{freeAtt.map((a) => <option key={a.id} value={`attachment:${a.id}`}>{a.title} ({ATTACHMENT_KIND[a.kind]})</option>)}</optgroup>}
          </Select>
          <Button disabled={!adding || items.length >= 30} data-testid="bundle-add" onClick={() => {
            const [type, id] = adding.split(":");
            setItems((xs) => [...xs, { type: type as BundleItem["type"], id: Number(id) }]);
            setAdding("");
          }}><Plus className="size-4" /> {t("Hinzufügen")}</Button>
          {appId != null && (
            <Button variant="ghost" title={t("Reihenfolge Anschreiben → Lebenslauf → Zeugnisse vorschlagen")} onClick={async () => {
              try { setItems(await api.bundleSuggest(appId)); } catch (e) { toast("error", errorMessage(e)); }
            }}><Sparkles className="size-4" /> {t("Vorschlag")}</Button>
          )}
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-2 border-t border-line px-5 py-3 mt-4">
        <Button onClick={() => void save()} disabled={!dirty || !title.trim()} data-testid="bundle-save">{t("Speichern")}</Button>
        <Button variant="primary" loading={building} disabled={!items.length || !title.trim()} onClick={() => void build()} data-testid="bundle-build"><FileStack className="size-4" /> {t("Zusammenfügen")}</Button>
        <Button onClick={() => void exportPdf()} disabled={!builtCurrent} data-testid="bundle-export" title={builtCurrent ? undefined : t("Erst (erneut) zusammenfügen")}><Download className="size-4" /> {t("Als PDF speichern")}</Button>
        <span className="ml-auto text-[0.75rem] text-subtle" data-testid="bundle-meta">
          {bundle.last_built_at ? t("Zuletzt zusammengefügt {d} · {n} Seiten · {s}", { d: fmtDateTime(bundle.last_built_at), n: bundle.pages ?? 0, s: fmtBytes(bundle.size) }) : t("Noch nicht zusammengefügt")}
          {bundle.last_built_at && !builtCurrent ? t(" · seitdem geändert") : ""}
        </span>
        <ConfirmDeleteButton label={t("Mappe löschen")} onConfirm={() => void mutate(() => api.bundleDelete(bundle.id), t("Mappe gelöscht")).then(onDeleted)} />
      </div>
      {result && (
        <div className="border-t border-line px-5 py-3 text-[0.786rem]" data-testid="bundle-result">
          <p className="font-medium">{t("{n} Seiten · {s}", { n: result.pages, s: fmtBytes(result.size) })}</p>
          <ul className="mt-1 grid grid-cols-2 gap-x-4 text-muted">{result.parts.map((p, i) => <li key={i}>{t("S. {a}–{b}: {title}", { a: p.start_page, b: p.start_page + p.pages - 1, title: p.title })}</li>)}</ul>
          {result.warnings.map((w, i) => <p key={i} className="mt-1 text-warning">⚠ {w}</p>)}
        </div>
      )}
      {pdf && (
        <div className="h-[560px] border-t border-line bg-bg/40" data-testid="bundle-preview">
          <PdfView data={pdf} zoom={0.8} />
        </div>
      )}
    </Card>
  );
}

/** Art aus dem Dateinamen vorschlagen (änderbar): Anschreiben, Lebenslauf, Zeugnis … */
export function guessKind(name: string): AttachmentKind {
  const n = name.toLowerCase();
  if (/anschreiben|cover.?letter|motivationsschreiben|bewerbungsschreiben/.test(n)) return "cover_letter";
  if (/lebenslauf|\bcv\b|_cv|cv_|resume|résumé/.test(n)) return "cv";
  if (/arbeitszeugnis|zwischenzeugnis|referenz/.test(n)) return "reference";
  if (/notenspiegel|notenübersicht|transcript|leistungsnachweis/.test(n)) return "transcript";
  return "certificate";
}

function AttachmentsCard({ attachments, apps }: { attachments: AttachmentRow[] | undefined; apps: ApplicationOverview[] }) {
  const toast = useApp((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<{ title: string; data: ArrayBuffer } | null>(null);
  const upload = async () => {
    const files = await pickPdfs();
    if (!files.length) return;
    setBusy(true);
    let ok = 0;
    for (const f of files) {
      if (f.size > MAX_FILE) {
        toast("error", t("„{name}“ ist zu groß (max. 20 MB)", { name: f.name }));
        continue;
      }
      try {
        await api.attachmentAdd(f.name, new Uint8Array(await f.arrayBuffer()), guessKind(f.name), null);
        ok++;
      } catch (e) {
        toast("error", t("„{name}“: {error}", { name: f.name, error: errorMessage(e) }));
      }
    }
    setBusy(false);
    if (ok) {
      toast("success", t("{n} Anlage(n) hinzugefügt", { n: ok }));
      useApp.getState().invalidate();
    }
  };
  const update = (a: AttachmentRow, patch: Partial<Pick<AttachmentRow, "title" | "kind" | "application_id">>) => {
    const n = { ...a, ...patch };
    if (!n.title.trim()) return;
    void mutate(() => api.attachmentUpdate(a.id, n.title, n.kind, n.application_id));
  };
  return (
    <Card data-testid="attachments">
      <CardHeader title={t("Eigene PDFs (Anschreiben, Lebenslauf, Zeugnisse)")} icon={<Paperclip className="size-4" />}
        subtitle={t("PDF-Dateien bis 20 MB; passwortgeschützte PDFs werden abgelehnt. Die Dateien werden lokal in der Datenbank gespeichert.")}
        action={<Button size="sm" variant="primary" loading={busy} onClick={() => void upload()} disabled={api.kind === "preview"} data-testid="attachment-upload"><Upload className="size-4" /> {t("PDF hinzufügen")}</Button>} />
      <div className="px-5 pb-4">
        {!attachments ? <Spinner /> : attachments.length === 0 ? <p className="text-[0.786rem] text-subtle">{t("Noch keine PDFs. Füge dein Anschreiben, deinen Lebenslauf und Zeugnisse als PDF hinzu – die Art wird aus dem Dateinamen vorgeschlagen und ist änderbar.")}</p> : (
          <ul className="divide-y divide-line">
            {attachments.map((a) => (
              <li key={a.id} className="flex items-center gap-2 py-2 text-[0.857rem]" data-testid="attachment-row">
                <Paperclip className="size-4 shrink-0 text-subtle" />
                <Input defaultValue={a.title} maxLength={200} aria-label={t("Titel der Anlage")} className="h-8 flex-1" onBlur={(e) => e.target.value !== a.title && update(a, { title: e.target.value })} />
                <Select value={a.kind} aria-label={t("Art")} className="h-8 w-52" onChange={(e) => update(a, { kind: e.target.value as AttachmentKind })}>
                  {Object.entries(ATTACHMENT_KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
                </Select>
                <Select value={a.application_id ?? ""} aria-label={t("Bewerbung")} className="h-8 w-52" onChange={(e) => update(a, { application_id: e.target.value ? Number(e.target.value) : null })}>
                  <option value="">{t("Für alle Bewerbungen")}</option>
                  {apps.map((x) => <option key={x.id} value={x.id}>{x.company_name}</option>)}
                </Select>
                <span className="w-20 text-right text-[0.75rem] text-subtle tabular-nums">{t("{n} S.", { n: a.pages })} · {fmtBytes(a.size)}</span>
                <Button size="icon" variant="ghost" aria-label={t("Vorschau")} onClick={async () => {
                  try { setPreview({ title: a.title, data: await api.attachmentPdf(a.id) }); } catch (e) { toast("error", errorMessage(e)); }
                }}><Eye className="size-4" /></Button>
                <ConfirmDeleteButton onConfirm={() => void mutate(() => api.attachmentDelete(a.id), t("Anlage gelöscht"))} />
              </li>
            ))}
          </ul>
        )}
      </div>
      <Dialog open={preview != null} onOpenChange={(o) => !o && setPreview(null)} title={preview?.title ?? ""} className="w-[min(900px,94vw)]">
        <div className="h-[70vh]">{preview && <PdfView data={preview.data} zoom={0.8} />}</div>
      </Dialog>
    </Card>
  );
}
