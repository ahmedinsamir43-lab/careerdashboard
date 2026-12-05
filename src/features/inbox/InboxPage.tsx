/** Inbox (I2): bewerbungsrelevante E-Mails – Gmail, GMX/WEB.DE (optional) oder Import (.eml / eingefügt). */
import {
  Archive, ArchiveRestore, ArrowRight, CalendarPlus, Clipboard, FileUp, History, Inbox, Info, Mail, MailOpen, Paperclip, RefreshCw, Search, Sparkles,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "@/lib/api";
import type { AppointmentKind, DateCandidate, EmailDetail, EmailRow, InboxFilter, MailCategory } from "@/lib/types";
import { fmtBytes, fmtDateTime, fmtShortDate } from "@/lib/domain/format";
import { statusMeta } from "@/lib/domain/status";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Dialog, EmptyState, Field, Input, Select, Spinner, Textarea, Tooltip, cn } from "@/components/ui";
import { ConflictList, useConflicts } from "@/features/calendar/AppointmentDialog";
import { DraftEditor, INTENTS, createFromTemplate } from "./DraftEditor";
import { mailAccounts, sendVia, syncAll, useInbox, type ConnectedAccount } from "./sync";
import { CATEGORY } from "./categories";


type Quick = "all" | "suggestions" | "unassigned" | "archived";

export function InboxPage() {
  const [quick, setQuick] = useState<Quick>("all");
  const [category, setCategory] = useState<MailCategory | "">("");
  const [query, setQuery] = useState("");
  const [q, setQ] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const [pasteOpen, setPasteOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const syncing = useInbox((s) => s.syncing);
  const toast = useApp((s) => s.toast);
  useEffect(() => {
    const t = setTimeout(() => setQ(query), 250);
    return () => clearTimeout(t);
  }, [query]);
  const filter: InboxFilter = { category, query: q, archived: quick === "archived", unassigned: quick === "unassigned", open_suggestions: quick === "suggestions" };
  const list = useData(() => api.inboxList(filter), [JSON.stringify(filter)]);
  const accounts = useData(() => mailAccounts(), []);
  const connected = accounts.data ?? [];

  const sync = async () => {
    try {
      const m = await syncAll("manual");
      if (m) toast("success", m);
    } catch (e) {
      toast("error", String((e as { message?: string }).message ?? e));
    }
  };
  const importFiles = async () => {
    const r = await mutate(() => api.mailImportFiles());
    if (r && r.files) toast(r.errors.length ? "error" : "success", `${r.new} importiert, ${r.duplicates} bereits vorhanden${r.errors.length ? `, Fehler: ${r.errors.join("; ")}` : ""}`);
  };

  return (
    <div className="flex h-full flex-col px-7 py-6" data-testid="inbox-page">
      <div className="mb-4 flex flex-wrap items-end gap-2">
        <div className="mr-auto">
          <h1 className="text-[1.5rem] font-semibold tracking-tight">Inbox</h1>
          <p className="text-[0.857rem] text-muted">
            {connected.length ? <>Verbunden mit {connected.map((a) => `${a.email} (${a.provider}${a.last_sync_at ? `, letzter Abruf ${fmtDateTime(a.last_sync_at)}` : ""})`).join(" · ")}</> : "Kein Konto verbunden – E-Mails als .eml importieren oder einfügen. Gmail bzw. GMX/WEB.DE optional unter Einstellungen."}
          </p>
          {connected.filter((a) => a.status === "error").map((a) => <p key={a.id} className="text-[0.786rem] text-danger">{a.email}: {a.last_error}</p>)}
        </div>
        <Button size="sm" variant="ghost" onClick={() => setHistoryOpen(true)}><History className="size-4" />Verlauf</Button>
        <Button size="sm" onClick={() => setPasteOpen(true)}><Clipboard className="size-4" />Einfügen</Button>
        <Button size="sm" onClick={() => void importFiles()}><FileUp className="size-4" />.eml importieren</Button>
        {connected.length > 0 && <Button size="sm" variant="primary" loading={syncing} onClick={() => void sync()}><RefreshCw className="size-4" />Abrufen</Button>}
      </div>
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(320px,420px)_1fr] gap-4">
        <div className="flex min-h-0 flex-col rounded-xl border border-line bg-card">
          <div className="space-y-2 border-b border-line p-2.5">
            <div className="flex flex-wrap gap-1">
              {([["all", "Alle"], ["suggestions", "Vorschläge"], ["unassigned", "Nicht zugeordnet"], ["archived", "Archiv"]] as [Quick, string][]).map(([k, l]) => (
                <button key={k} type="button" onClick={() => setQuick(k)} className={cn("rounded-md px-2 py-1 text-[0.75rem]", quick === k ? "bg-primary/15 text-fg" : "text-muted hover:bg-hover")}>{l}</button>
              ))}
            </div>
            <div className="flex gap-1.5">
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-subtle" />
                <Input aria-label="E-Mails durchsuchen" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Suchen …" className="h-8 pl-7 text-[0.786rem]" />
              </div>
              <Select aria-label="Kategorie" value={category} onChange={(e) => setCategory(e.target.value as MailCategory | "")} className="h-8 w-40 text-[0.786rem]">
                <option value="">Alle Kategorien</option>
                {Object.entries(CATEGORY).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
              </Select>
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto" data-testid="mail-list">
            {list.loading && !list.data && <div className="grid place-items-center p-6"><Spinner /></div>}
            {list.data?.length === 0 && <div className="p-6"><EmptyState icon={<Inbox className="size-5" />} title="Keine E-Mails">{category === "" ? "Job-Alerts sind ausgeblendet (Filter „Job-Alert“)." : null}</EmptyState></div>}
            {list.data?.map((m) => <MailRow key={m.id} m={m} active={m.id === selected} onClick={() => setSelected(m.id)} />)}
          </div>
        </div>
        <div className="min-h-0 overflow-y-auto rounded-xl border border-line bg-card">
          {selected ? <MailDetail id={selected} accounts={connected} onGone={() => setSelected(null)} /> : (
            <div className="p-10"><EmptyState icon={<Mail className="size-5" />} title="E-Mail auswählen">Klassifikation und Zuordnung erfolgen regelbasiert und lokal; Statusänderungen nur nach Bestätigung (oder per aktivierter Regel).</EmptyState></div>
          )}
        </div>
      </div>
      <PasteDialog open={pasteOpen} onClose={(id) => { setPasteOpen(false); if (id) setSelected(id); }} />
      <SyncHistory open={historyOpen} onClose={() => setHistoryOpen(false)} />
    </div>
  );
}

function MailRow({ m, active, onClick }: { m: EmailRow; active: boolean; onClick: () => void }) {
  const cat = CATEGORY[m.category];
  return (
    <button type="button" onClick={onClick} data-testid="mail-row"
      className={cn("block w-full border-b border-line px-3 py-2.5 text-left hover:bg-hover", active && "bg-primary/10", !m.is_read && "border-l-2 border-l-primary")}>
      <div className="flex items-center gap-2">
        <span className={cn("flex-1 truncate text-[0.857rem]", !m.is_read && "font-semibold")}>{m.from_name || m.from_addr}</span>
        <span className="shrink-0 text-[0.714rem] text-subtle">{fmtShortDate(m.received_at)}</span>
      </div>
      <div className={cn("truncate text-[0.821rem]", !m.is_read ? "text-fg" : "text-muted")}>{m.subject || "(kein Betreff)"}</div>
      <div className="mt-1 flex flex-wrap items-center gap-1.5">
        <Badge color={cat.color}>{cat.label}</Badge>
        {m.application && <span className="truncate text-[0.714rem] text-muted">→ {m.application.position} · {m.application.company}</span>}
        {m.suggested_status && <Badge color="var(--c-warning)">Vorschlag: {statusMeta(m.suggested_status).label}</Badge>}
        {m.attachment_count > 0 && <Paperclip className="size-3 text-subtle" />}
      </div>
    </button>
  );
}

function MailDetail({ id, accounts, onGone }: { id: number; accounts: ConnectedAccount[]; onGone: () => void }) {
  const { data: m, error } = useData(() => api.inboxGet(id), [id]);
  const apps = useData(() => api.applicationOverview(false), []);
  const openDetail = useApp((s) => s.openDetail);
  const [termin, setTermin] = useState<DateCandidate | null>(null);
  const [intent, setIntent] = useState<(typeof INTENTS)[number]["id"] | undefined>();
  if (error) return <p className="p-6 text-danger">{error}</p>;
  if (!m) return <div className="grid place-items-center p-10"><Spinner /></div>;
  const cat = CATEGORY[m.category];
  const update = (patch: Parameters<typeof api.inboxUpdate>[1], msg?: string) => mutate(() => api.inboxUpdate(m.id, patch), msg);

  return (
    <div className="space-y-4 p-5" data-testid="mail-detail">
      <div>
        <div className="flex items-start gap-2">
          <h2 className="flex-1 text-[1.071rem] font-semibold">{m.subject || "(kein Betreff)"}</h2>
          <Tooltip content="Als ungelesen markieren"><Button size="icon" variant="ghost" aria-label="Als ungelesen markieren" onClick={() => void update({ is_read: false })}><MailOpen className="size-4" /></Button></Tooltip>
          <Tooltip content={m.archived ? "Aus Archiv holen" : "Archivieren"}>
            <Button size="icon" variant="ghost" aria-label={m.archived ? "Aus Archiv holen" : "Archivieren"} onClick={() => void update({ archived: !m.archived }, m.archived ? "Wiederhergestellt" : "Archiviert").then(onGone)}>
              {m.archived ? <ArchiveRestore className="size-4" /> : <Archive className="size-4" />}
            </Button>
          </Tooltip>
        </div>
        <p className="text-[0.821rem] text-muted">{m.from_name ? `${m.from_name} <${m.from_addr}>` : m.from_addr} · {fmtDateTime(m.received_at)} · {m.source === "gmail" ? "Gmail" : m.source === "imap" ? "IMAP" : "Import"}</p>
      </div>

      <div className="grid gap-3 rounded-xl border border-line bg-bg/40 p-3 sm:grid-cols-2">
        <Field label="Kategorie" hint={m.category_source === "manual" ? "manuell gesetzt" : m.confidence != null ? `regelbasiert, Sicherheit ${Math.round(m.confidence * 100)} %` : undefined}>
          {(fid) => (
            <Select id={fid} value={m.category} onChange={(e) => void update({ category: e.target.value as MailCategory }, "Kategorie geändert")} style={{ color: cat.color }}>
              {Object.entries(CATEGORY).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
            </Select>
          )}
        </Field>
        <Field label="Bewerbung" hint={m.application_id ? <button type="button" className="text-primary hover:underline" onClick={() => openDetail(m.application_id!)}>Bewerbung öffnen</button> : "nicht eindeutig zugeordnet"}>
          {(fid) => (
            <Select id={fid} value={m.application_id ?? ""} onChange={(e) => void update({ application_id: e.target.value ? Number(e.target.value) : null }, "Zuordnung geändert")}>
              <option value="">– keine –</option>
              {apps.data?.map((a) => <option key={a.id} value={a.id}>{a.position} · {a.company_name}</option>)}
            </Select>
          )}
        </Field>
        {m.reasons.length > 0 && (
          <details className="sm:col-span-2 text-[0.75rem] text-muted">
            <summary className="flex cursor-pointer items-center gap-1"><Info className="size-3.5" />Begründung</summary>
            <ul className="mt-1 list-disc pl-5">{m.reasons.map((r, i) => <li key={i}>{r}</li>)}</ul>
          </details>
        )}
      </div>

      {m.suggested_status && m.application && (
        <div className="flex flex-wrap items-center gap-2 rounded-xl border border-warning/40 bg-warning/10 px-3 py-2.5 text-[0.857rem]" data-testid="status-suggestion">
          <span>Statusvorschlag:</span>
          <Badge color={statusMeta(m.application.status).color}>{statusMeta(m.application.status).label}</Badge>
          <ArrowRight className="size-3.5" />
          <Badge color={statusMeta(m.suggested_status).color}>{statusMeta(m.suggested_status).label}</Badge>
          <span className="ml-auto flex gap-1.5">
            <Button size="sm" variant="ghost" onClick={() => void update({ handled: true }, "Vorschlag verworfen")}>Verwerfen</Button>
            <Button size="sm" variant="primary" onClick={() => void mutate(() => api.inboxApplyStatus(m.id), `Status: ${statusMeta(m.suggested_status!).label}`)}>Übernehmen</Button>
          </span>
        </div>
      )}

      {(m.date_candidates.length > 0 || m.appointments.length > 0) && (
        <div className="space-y-1.5">
          <h3 className="text-[0.786rem] font-medium text-muted">Erkannte Termine</h3>
          {m.appointments.map((a) => <p key={a.id} className="text-[0.821rem] text-success">✓ Termin angelegt: {a.title} · {fmtDateTime(a.starts_at)}</p>)}
          {m.date_candidates.map((d, i) => (
            <div key={i} className="flex items-center gap-2 rounded-lg border border-line px-2.5 py-1.5 text-[0.821rem]">
              <span className="font-medium tabular-nums">{d.all_day ? fmtShortDate(d.starts_at.slice(0, 10)) : fmtDateTime(d.starts_at)}{d.ends_at ? `–${d.ends_at.slice(11)}` : ""}</span>
              <span className="flex-1 truncate text-muted" title={d.snippet}>„{d.snippet}“</span>
              <Button size="sm" onClick={() => setTermin(d)}><CalendarPlus className="size-3.5" />Als Termin</Button>
            </div>
          ))}
        </div>
      )}

      {m.attachments.length > 0 && (
        <div className="text-[0.786rem]">
          <h3 className="mb-1 font-medium text-muted">Anhänge (nur Angaben, Inhalte werden nicht geladen)</h3>
          <ul className="space-y-0.5">{m.attachments.map((a, i) => <li key={i} className="flex items-center gap-1.5"><Paperclip className="size-3 text-subtle" />{a.name}<span className="text-subtle">{a.mime} · {fmtBytes(a.size)}</span></li>)}</ul>
        </div>
      )}

      <pre className="max-h-[40vh] overflow-y-auto rounded-xl border border-line bg-bg/40 p-3 font-sans text-[0.857rem] leading-relaxed whitespace-pre-wrap" data-testid="mail-body">{m.body || "(kein Text)"}</pre>

      <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <h3 className="mr-1 text-[0.786rem] font-medium text-muted">Antwort entwerfen:</h3>
          {INTENTS.filter((x) => x.id !== "followup").map((x) => (
            <Button key={x.id} size="sm" variant="ghost" onClick={async () => { setIntent(x.id); await createFromTemplate(x.id, m.id, m.application_id); }}>{x.label}</Button>
          ))}
        </div>
        {m.drafts.map((d) => <DraftEditor key={d.id} draft={d} email={m} via={sendVia(accounts, m.source)} intent={intent} />)}
        {m.drafts.length > 0 && <p className="flex items-center gap-1 text-[0.714rem] text-subtle"><Sparkles className="size-3" />Vorlagen sind regelbasiert; die optionale KI-Überarbeitung ist ein Vorschlag und wird vor der Übernahme angezeigt.</p>}
      </div>

      {termin && <TerminDialog email={m} candidate={termin} onClose={() => setTermin(null)} />}
    </div>
  );
}

function TerminDialog({ email, candidate, onClose }: { email: EmailDetail; candidate: DateCandidate; onClose: () => void }) {
  const [d, setD] = useState({ title: email.application ? `Interview · ${email.application.company}` : email.subject, starts_at: candidate.starts_at, ends_at: candidate.ends_at ?? "", all_day: candidate.all_day, prep_minutes: 30, kind: (email.category === "invitation" ? "interview" : "other") as AppointmentKind, location: "" });
  const conflicts = useConflicts(d);
  const [saving, setSaving] = useState(false);
  const save = async () => {
    setSaving(true);
    const r = await mutate(() => api.inboxCreateAppointment(email.id, { ...d, ends_at: d.ends_at || null, reminder_minutes: 60 }), "Termin angelegt");
    setSaving(false);
    if (r) onClose();
  };
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()} title="Termin aus E-Mail übernehmen" description="Bitte Datum und Uhrzeit prüfen – die Erkennung ist regelbasiert und kann irren."
      footer={<><Button variant="ghost" onClick={onClose}>Abbrechen</Button><Button variant="primary" loading={saving} disabled={!d.title.trim() || !d.starts_at} onClick={() => void save()}>Termin anlegen</Button></>}>
      <div className="grid grid-cols-2 gap-3" data-testid="termin-dialog">
        <Field label="Titel" className="col-span-2">{(id) => <Input id={id} value={d.title} onChange={(e) => setD({ ...d, title: e.target.value })} />}</Field>
        <Field label="Beginn">{(id) => <Input id={id} type="datetime-local" value={d.starts_at} onChange={(e) => setD({ ...d, starts_at: e.target.value, all_day: false })} />}</Field>
        <Field label="Ende">{(id) => <Input id={id} type="datetime-local" value={d.ends_at} onChange={(e) => setD({ ...d, ends_at: e.target.value })} />}</Field>
        <Field label="Vorbereitung (Min.)">{(id) => <Input id={id} type="number" min={0} max={1440} value={d.prep_minutes} onChange={(e) => setD({ ...d, prep_minutes: Math.max(0, Number(e.target.value)) })} />}</Field>
        <Field label="Ort / Link">{(id) => <Input id={id} value={d.location} onChange={(e) => setD({ ...d, location: e.target.value })} />}</Field>
        <p className="col-span-2 text-[0.75rem] text-subtle">Quelle: „{candidate.snippet}“</p>
        <div className="col-span-2"><ConflictList conflicts={conflicts} /></div>
      </div>
    </Dialog>
  );
}

function PasteDialog({ open, onClose }: { open: boolean; onClose: (id?: number) => void }) {
  const [raw, setRaw] = useState("");
  const [busy, setBusy] = useState(false);
  const toast = useApp((s) => s.toast);
  useEffect(() => {
    if (!open) setRaw("");
  }, [open]);
  const go = async () => {
    setBusy(true);
    const r = await mutate(() => api.mailImportText(raw));
    setBusy(false);
    if (!r) return;
    if (!r.stored) {
      toast("info", "Diese E-Mail ist bereits vorhanden");
      onClose();
      return;
    }
    toast("success", `Importiert als „${CATEGORY[r.stored.category as MailCategory]?.label ?? r.stored.category}“${r.stored.auto_status ? ` · Status automatisch: ${statusMeta(r.stored.auto_status as never).label}` : ""}`);
    onClose(r.stored.id);
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="E-Mail einfügen" className="w-[min(760px,94vw)]"
      description="Quelltext (.eml, „Original anzeigen“) oder kopierte Nachricht mit Kopfzeilen (Von, Betreff, Datum) einfügen. Wird lokal ausgewertet."
      footer={<><Button variant="ghost" onClick={() => onClose()}>Abbrechen</Button><Button variant="primary" loading={busy} disabled={raw.trim().length < 20} onClick={() => void go()}>Importieren</Button></>}>
      <Textarea aria-label="E-Mail-Quelltext" rows={14} value={raw} onChange={(e) => setRaw(e.target.value)} className="font-mono text-[0.75rem]"
        placeholder={"From: Personal <hr@firma.de>\nSubject: Einladung zum Vorstellungsgespräch\nDate: Tue, 12 Jan 2027 09:15:00 +0100\n\nSehr geehrte …"} />
    </Dialog>
  );
}

function SyncHistory({ open, onClose }: { open: boolean; onClose: () => void }) {
  const runs = useData(() => (open ? api.syncRuns(50) : Promise.resolve([])), [open]);
  const KIND = { mail: "E-Mail", calendar: "Kalender", import: "Import" } as const;
  const TRIG = { manual: "manuell", auto: "automatisch", import: "Import" } as const;
  const rows = useMemo(() => runs.data ?? [], [runs.data]);
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Sync-Verlauf" className="w-[min(820px,94vw)]"
      description="Automatische Abgleiche laufen nur, solange CAREER OS geöffnet und das Fenster sichtbar ist.">
      {!rows.length ? <EmptyState title="Noch keine Abgleiche" /> : (
        <table className="w-full text-[0.786rem]" data-testid="sync-history">
          <thead className="text-left text-subtle"><tr><th className="py-1">Zeit</th><th>Art</th><th>Konto</th><th>Auslöser</th><th>Status</th><th className="text-right">Geprüft</th><th className="text-right">Neu</th><th className="pl-3">Hinweis</th></tr></thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} className="border-t border-line">
                <td className="py-1 tabular-nums">{fmtDateTime(r.started_at)}</td>
                <td>{KIND[r.kind]}</td>
                <td className="max-w-[160px] truncate text-muted">{r.account || "–"}</td>
                <td>{TRIG[r.trigger]}</td>
                <td className={cn(r.status === "error" ? "text-danger" : r.status === "ok" ? "text-success" : "text-muted")}>{r.status === "ok" ? "erfolgreich" : r.status === "error" ? "Fehler" : "läuft"}</td>
                <td className="text-right tabular-nums">{r.fetched}</td>
                <td className="text-right tabular-nums">{r.new_count}</td>
                <td className="max-w-[260px] truncate pl-3 text-muted" title={r.message}>{r.message}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Dialog>
  );
}
