import { useState } from "react";
import { BookOpen, ExternalLink, Globe, Plus, Search, Sparkles, TriangleAlert } from "lucide-react";
import { api } from "@/lib/api";
import { fmtDate, fmtDateTime } from "@/lib/domain/format";
import type { IvOverviewRow, IvResearch } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, ConfirmDeleteButton, EmptyState, Field, Input, LabeledSwitch, Spinner, Textarea } from "@/components/ui";
import { useAi } from "../ai/store";
import { SOURCE_KIND, SOURCE_STATUS, quoteCount, quoteForRef } from "./iv";

const STATUS: Record<IvResearch["status"], { label: string; color: string }> = {
  ok: { label: "vollständig", color: "var(--c-success)" },
  partial: { label: "teilweise (einige Quellen fehlerhaft)", color: "var(--c-warning)" },
  error: { label: "keine verwertbare Quelle", color: "var(--c-danger)" },
};

/** V1: Unternehmensrecherche – nur wörtliche Zitate mit Quelle und Abrufdatum. */
export function ResearchView({ row }: { row: IvOverviewRow }) {
  const research = useData(() => api.researchLatest(row.company_id), [row.company_id]);
  const [wiki, setWiki] = useState(true);
  const [running, setRunning] = useState(false);
  const openDetail = useApp((s) => s.openDetail);
  const r = research.data;

  const run = async () => {
    setRunning(true);
    await mutate(() => api.researchRun(row.company_id, wiki), "Recherche abgeschlossen");
    setRunning(false);
  };

  return (
    <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_340px]">
      <div className="flex min-w-0 flex-col gap-5">
        <Card>
          <CardHeader
            icon={<Search className="size-4" />}
            title={`Recherche: ${row.company}`}
            subtitle={
              row.website
                ? <>Website <span className="font-mono">{row.website}</span> · robots.txt wird beachtet, höchstens 8 Seiten, gedrosselt</>
                : <>Keine Website hinterlegt – <button type="button" className="text-primary hover:underline" onClick={() => openDetail(row.id)}>im Unternehmen ergänzen</button> oder eigene Quellen nutzen</>
            }
            action={<Button variant="primary" data-testid="research-run" loading={running} onClick={run}><Globe className="size-4" />{r ? "Neu recherchieren" : "Recherche starten"}</Button>}
          />
          <div className="flex flex-wrap items-center gap-4 px-5 pb-4 text-[0.786rem] text-muted">
            <LabeledSwitch checked={wiki} onChange={setWiki} label="Wikipedia einbeziehen (nur der Unternehmensname wird übertragen)" />
            {running && <span>Abruf läuft – je Seite mit Pause, das dauert etwas …</span>}
          </div>
        </Card>

        {research.loading && !r ? (
          <div className="grid place-items-center py-10"><Spinner /></div>
        ) : !r ? (
          <Card><EmptyState icon={<BookOpen className="size-6" />} title="Noch keine Recherche">Die Recherche sammelt Geschäftsmodell, Produkte, Branche, Werte, Strategie und Aktuelles – ausschließlich als Zitate mit Quelle.</EmptyState></Card>
        ) : (
          <ResearchResult r={r} />
        )}
      </div>
      <div className="flex flex-col gap-5">
        {r && <Sources r={r} />}
        <Notes companyId={row.company_id} />
      </div>
    </div>
  );
}

function SourceRef({ r, index }: { r: IvResearch; index: number }) {
  const s = r.sources[index];
  if (!s) return null;
  return (
    <a href={s.url || undefined} target="_blank" rel="noreferrer noopener" className="ml-1 inline-flex items-center gap-0.5 text-[0.714rem] text-primary hover:underline" title={`${s.title || s.url} · abgerufen ${fmtDateTime(s.fetched_at)}`}>
      [{index + 1}]
    </a>
  );
}

function ResearchResult({ r }: { r: IvResearch }) {
  const total = quoteCount(r);
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 text-[0.786rem]" data-testid="research-result">
        <Badge color={STATUS[r.status].color}>{STATUS[r.status].label}</Badge>
        <Badge>{total} belegte Zitate</Badge>
        <span className="text-muted">Stand {fmtDateTime(r.created_at)} · Texte sind wörtliche Auszüge der Quellen, Zuordnung zu Abschnitten automatisch (Stichwörter)</span>
      </div>
      <AiSummary r={r} />
      <div className="grid gap-4 lg:grid-cols-2">
        {r.labels.map(({ key, label }) => {
          const items = r.sections[key] ?? [];
          return (
            <Card key={key} data-testid={`research-section-${key}`}>
              <CardHeader title={label} subtitle={items.length ? `${items.length} Zitat${items.length === 1 ? "" : "e"}` : "keine Angaben in den Quellen gefunden"} />
              {items.length > 0 && (
                <ul className="flex flex-col gap-2 px-5 pb-4">
                  {items.map((it, i) => (
                    <li key={i} className="border-l-2 border-line-strong pl-3 text-[0.857rem]">
                      „{it.text}“<SourceRef r={r} index={it.source} />
                    </li>
                  ))}
                </ul>
              )}
            </Card>
          );
        })}
      </div>
      {r.log.length > 0 && (
        <details className="text-[0.786rem] text-muted">
          <summary className="cursor-pointer">Protokoll ({r.log.length})</summary>
          <ul className="mt-2 list-disc pl-5">{r.log.map((l, i) => <li key={i} className="break-all">{l}</li>)}</ul>
        </details>
      )}
    </>
  );
}

function AiSummary({ r }: { r: IvResearch }) {
  const ai = useAi((s) => s.status);
  const [busy, setBusy] = useState(false);
  const total = quoteCount(r);
  const job = r.ai;
  const out = job?.output;
  return (
    <Card>
      <CardHeader
        icon={<Sparkles className="size-4 text-ai" />}
        title="KI-Zusammenfassung (optional)"
        subtitle="Lokales Modell; jede Aussage muss auf Zitate verweisen – Unbelegtes wird automatisch entfernt."
        action={
          <Button variant="ai" size="sm" loading={busy} disabled={!total || !ai?.reachable || job?.status === "queued" || job?.status === "running"}
            onClick={async () => { setBusy(true); await mutate(() => api.researchAi(r.id), "KI-Zusammenfassung eingereiht"); setBusy(false); }}>
            {out ? "Neu zusammenfassen" : "Zusammenfassen"}
          </Button>
        }
      />
      <div className="px-5 pb-4 text-[0.857rem]">
        {!ai?.reachable && !job && <p className="text-muted">Ollama ist nicht erreichbar – die Recherche funktioniert vollständig ohne KI.</p>}
        {job && (job.status === "queued" || job.status === "running") && <p className="flex items-center gap-2 text-muted"><Spinner />Auftrag #{job.job_id} {job.status === "queued" ? "wartet" : "läuft"} …</p>}
        {job?.status === "error" && <p className="text-danger">{job.error}</p>}
        {out && (
          <div className="flex flex-col gap-2" data-testid="research-ai">
            <Badge color="var(--c-ai)" className="self-start">KI-generiert · gegen Zitate geprüft · {job?.model}</Badge>
            {out.overview && <p>{out.overview}</p>}
            <ul className="list-disc pl-5">
              {out.points.map((p, i) => (
                <li key={i}>
                  {p.text}
                  {p.refs.map((ref) => {
                    const q = quoteForRef(r, ref);
                    return q ? <SourceRef key={ref} r={r} index={q.source} /> : null;
                  })}
                </li>
              ))}
            </ul>
            {out._warnings?.map((w, i) => <p key={i} className="flex items-center gap-1 text-[0.786rem] text-warning"><TriangleAlert className="size-3.5" />{w}</p>)}
          </div>
        )}
      </div>
    </Card>
  );
}

function Sources({ r }: { r: IvResearch }) {
  return (
    <Card data-testid="research-sources">
      <CardHeader title="Quellen" subtitle="Nummern entsprechen den Verweisen an den Zitaten" />
      <ol className="flex flex-col gap-2 px-5 pb-4 text-[0.786rem]">
        {r.sources.map((s, i) => (
          <li key={i} className="flex flex-col gap-0.5">
            <div className="flex items-center gap-1.5">
              <span className="text-muted">[{i + 1}]</span>
              <Badge>{SOURCE_KIND[s.kind] ?? s.kind}</Badge>
              <Badge color={SOURCE_STATUS[s.status]?.color}>{SOURCE_STATUS[s.status]?.label ?? s.status}</Badge>
            </div>
            {s.url ? (
              <a href={s.url} target="_blank" rel="noreferrer noopener" className="flex items-center gap-1 break-all text-primary hover:underline">
                {s.title || s.url} <ExternalLink className="size-3 shrink-0" />
              </a>
            ) : (
              <span>{s.title}</span>
            )}
            <span className="text-subtle">abgerufen {fmtDate(s.fetched_at)}{s.error ? ` · ${s.error}` : ""}</span>
          </li>
        ))}
      </ol>
    </Card>
  );
}

function Notes({ companyId }: { companyId: number }) {
  const notes = useData(() => api.researchNotes(companyId), [companyId]);
  const [form, setForm] = useState({ title: "", url: "", text: "" });
  const [open, setOpen] = useState(false);
  const save = async () => {
    const ok = await mutate(() => api.researchNoteAdd(companyId, form), "Quelle gespeichert – fließt in die nächste Recherche ein");
    if (ok !== undefined) {
      setForm({ title: "", url: "", text: "" });
      setOpen(false);
    }
  };
  return (
    <Card>
      <CardHeader title="Eigene Quellen" subtitle="Artikel, Geschäftsbericht, Gesprächsnotizen – eingefügter Text, wird nicht abgerufen"
        action={!open && <Button size="sm" data-testid="note-add" onClick={() => setOpen(true)}><Plus className="size-4" />Hinzufügen</Button>} />
      <div className="flex flex-col gap-3 px-5 pb-4">
        {open && (
          <div className="flex flex-col gap-2">
            <Field label="Titel">{(id) => <Input id={id} data-testid="note-title" value={form.title} onChange={(e) => setForm({ ...form, title: e.target.value })} />}</Field>
            <Field label="Link (optional, nur als Verweis)">{(id) => <Input id={id} placeholder="https://…" value={form.url} onChange={(e) => setForm({ ...form, url: e.target.value })} />}</Field>
            <Field label="Text">{(id) => <Textarea id={id} data-testid="note-text" rows={5} value={form.text} onChange={(e) => setForm({ ...form, text: e.target.value })} />}</Field>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={() => setOpen(false)}>Abbrechen</Button>
              <Button variant="primary" size="sm" data-testid="note-save" disabled={!form.title.trim() || !form.text.trim()} onClick={save}>Speichern</Button>
            </div>
          </div>
        )}
        {(notes.data ?? []).map((n) => (
          <div key={n.id} className="flex items-start gap-2 text-[0.786rem]">
            <div className="min-w-0 flex-1">
              <div className="font-medium">{n.title}</div>
              <div className="line-clamp-2 text-muted">{n.preview}</div>
              <div className="text-subtle">{n.chars.toLocaleString("de-DE")} Zeichen · {fmtDate(n.created_at)}</div>
            </div>
            <ConfirmDeleteButton onConfirm={() => void mutate(() => api.researchNoteDelete(n.id), "Quelle gelöscht")} />
          </div>
        ))}
        {!open && !notes.data?.length && <p className="text-[0.786rem] text-muted">Keine eigenen Quellen.</p>}
      </div>
    </Card>
  );
}
