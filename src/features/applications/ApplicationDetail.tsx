import {
  Archive, ArchiveRestore, Files, MessagesSquare, CalendarClock, Mail, Check, ExternalLink, History, ListTodo, Ellipsis, Plus, StickyNote, Trash2, X, Briefcase, FileText, Building2, Target,
} from "lucide-react";
import { useEffect, useState } from "react";
import type { Appointment, AppointmentKind, ApplicationDetail as Detail, Company, Status, Task } from "@/lib/types";
import { api } from "@/lib/api";
import { PRIORITY_LABELS, STATUSES, statusMeta } from "@/lib/domain/status";
import { fmtDate, fmtDateTime, relativeDays, todayIso } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import {
  Badge, Button, Dialog, Drawer, DrawerClose, EmptyState, Field, Input, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select, Spinner, Tabs, Textarea, cn,
} from "@/components/ui";
import { ApplicationFields, EMPTY_FORM, formToInput, validateForm, type FormState } from "./ApplicationForm";
import { CompanyAvatar, MatchBadge } from "./ApplicationCard";
import { ApplicationDocuments } from "../documents/ApplicationDocuments";
import { JobAnalyst, MatchingPanel } from "../ai/MatchingPanel";
import { AppointmentDialog, emptyAppointment, fromAppointment, type AppointmentDraft } from "../calendar/AppointmentDialog";
import { DraftEditor, createFromTemplate } from "../inbox/DraftEditor";
import { CATEGORY } from "../inbox/categories";
import { mailAccounts, sendVia } from "../inbox/sync";
import { locale, t } from "@/lib/i18n";

type Tab = "overview" | "job" | "matching" | "documents" | "tasks" | "appointments" | "mails" | "notes" | "history";

function toForm(d: Detail): FormState {
  return {
    ...EMPTY_FORM,
    company_name: d.company_name, position: d.position, location: d.location, remote_type: d.remote_type,
    employment_type: d.employment_type, career_level: d.career_level, source: d.source, job_url: d.job_url,
    job_description: d.job_description, salary_min: d.salary_min?.toString() ?? "", salary_max: d.salary_max?.toString() ?? "",
    salary_currency: d.salary_currency, priority: String(d.priority), applied_on: d.applied_on ?? "", deadline: d.deadline ?? "",
    contact_name: d.contact_name, contact_email: d.contact_email, contact_phone: d.contact_phone, notes: d.notes,
  };
}

export function ApplicationDetailDrawer() {
  const id = useApp((s) => s.detailId);
  const openDetail = useApp((s) => s.openDetail);
  const [tab, setTab] = useState<Tab>("overview");
  const { data: app, error } = useData(() => (id != null ? api.applicationGet(id) : Promise.resolve(undefined)), [id]);
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => setTab("overview"), [id]);

  const close = () => openDetail(null);
  const header = app && (
    <div className="border-b border-line px-6 pt-5 pb-0">
      <div className="flex items-start gap-3">
        <CompanyAvatar name={app.company_name} size={44} />
        <div className="min-w-0 flex-1">
          <h2 className="text-[1.214rem] leading-tight font-semibold">{app.position}</h2>
          <p className="mt-0.5 text-muted">{app.company_name}{app.location && ` · ${app.location}`}</p>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <StatusSelect app={app} />
            <MatchBadge score={app.match_score} />
            {app.archived && <Badge>{t("Archiviert")}</Badge>}
            <Badge>{t("Priorität {p}", { p: PRIORITY_LABELS[app.priority] })}</Badge>
            {app.job_url && (
              <a href={app.job_url} target="_blank" rel="noreferrer noopener" className="inline-flex items-center gap-1 text-[0.786rem] text-primary hover:underline">
                {t("Anzeige")} <ExternalLink className="size-3" />
              </a>
            )}
          </div>
        </div>
        <Button variant="ghost" size="sm" data-testid="open-interview" onClick={() => useApp.getState().openInterview(app.id)}><MessagesSquare className="size-4" />{t("Interview vorbereiten")}</Button>
        <Menu>
          <MenuTrigger asChild><Button variant="ghost" size="icon" aria-label={t("Aktionen")}><Ellipsis className="size-4" /></Button></MenuTrigger>
          <MenuContent>
            <MenuItem onSelect={() => void mutate(() => api.applicationArchive(app.id, !app.archived), app.archived ? t("Wiederhergestellt") : t("Archiviert"))}>
              {app.archived ? <><ArchiveRestore className="size-4" /> {t("Wiederherstellen")}</> : <><Archive className="size-4" /> {t("Archivieren")}</>}
            </MenuItem>
            <MenuSeparator />
            <MenuItem danger onSelect={() => setConfirmDelete(true)}><Trash2 className="size-4" /> {t("Endgültig löschen …")}</MenuItem>
          </MenuContent>
        </Menu>
        <DrawerClose asChild><Button variant="ghost" size="icon" aria-label={t("Schließen")}><X className="size-4" /></Button></DrawerClose>
      </div>
      <Tabs className="mt-4 mb-3" value={tab} onChange={setTab} items={[
        { id: "overview", label: <><Briefcase className="size-3.5" />{t("Überblick")}</> },
        { id: "job", label: <><FileText className="size-3.5" />{t("Stellenanzeige")}</> },
        { id: "matching", label: <><Target className="size-3.5" />{t("Matching")}</> },
        { id: "documents", label: <><Files className="size-3.5" />{t("Dokumente")} {app.documents_count > 0 && <span className="text-muted">{app.documents_count}</span>}</> },
        { id: "tasks", label: <><ListTodo className="size-3.5" />{t("Aufgaben")} {app.open_tasks > 0 && <span className="text-primary">{app.open_tasks}</span>}</> },
        { id: "appointments", label: <><CalendarClock className="size-3.5" />{t("Termine")}</> },
        { id: "mails", label: <><Mail className="size-3.5" />{t("E-Mails")}</> },
        { id: "notes", label: <><StickyNote className="size-3.5" />{t("Notizen")} {app.notes_count > 0 && <span className="text-muted">{app.notes_count}</span>}</> },
        { id: "history", label: <><History className="size-3.5" />{t("Verlauf")}</> },
      ]} />
    </div>
  );

  return (
    <Drawer open={id != null} onOpenChange={(o) => !o && close()} title={app ? `${app.position} – ${app.company_name}` : t("Bewerbung")} header={header}>
      {error && <p className="p-6 text-danger">{error}</p>}
      {!app && !error && <div className="grid h-40 place-items-center"><Spinner /></div>}
      {app && (
        <div className="px-6 py-5">
          {tab === "overview" && <OverviewTab app={app} />}
          {tab === "job" && <JobTab app={app} />}
          {tab === "matching" && <MatchingPanel subjectType="application" id={app.id} hasText={app.job_description.trim().length > 0} />}
          {tab === "documents" && <ApplicationDocuments app={app} />}
          {tab === "tasks" && <TasksTab appId={app.id} />}
          {tab === "appointments" && <AppointmentsTab appId={app.id} />}
          {tab === "mails" && <MailsTab appId={app.id} />}
          {tab === "notes" && <NotesTab appId={app.id} />}
          {tab === "history" && <HistoryTab appId={app.id} />}
        </div>
      )}
      {app && (
        <Dialog open={confirmDelete} onOpenChange={setConfirmDelete} title={t("Bewerbung löschen?")}
          description={t("Die Bewerbung wird mit Aufgaben, Terminen, Notizen und Statusverlauf dauerhaft gelöscht. Archivieren behält die Daten für Auswertungen.")}
          footer={<>
            <Button variant="ghost" onClick={() => setConfirmDelete(false)}>{t("Abbrechen")}</Button>
            <Button variant="danger" onClick={async () => {
              const ok = await mutate(() => api.applicationDelete(app.id).then(() => true), t("Bewerbung gelöscht"));
              setConfirmDelete(false);
              if (ok) close();
            }}>{t("Löschen")}</Button>
          </>}>
          <p className="text-[0.857rem]"><b>{app.position}</b> {t("bei")} <b>{app.company_name}</b></p>
        </Dialog>
      )}
    </Drawer>
  );
}

function StatusSelect({ app }: { app: Detail }) {
  const meta = statusMeta(app.status);
  return (
    <select
      aria-label={t("Status ändern")}
      value={app.status}
      onChange={(e) => {
        const to = e.target.value as Status;
        void mutate(() => api.applicationMove(app.id, to, []), t("Status: {status}", { status: statusMeta(to).label }));
      }}
      className="h-6 cursor-pointer rounded-md border-0 px-2 text-[0.75rem] font-semibold outline-none"
      style={{ background: `color-mix(in srgb, ${meta.color} 18%, transparent)`, color: meta.color }}
    >
      {STATUSES.map((s) => <option key={s.id} value={s.id} className="bg-nav text-fg">{s.label}</option>)}
    </select>
  );
}

function OverviewTab({ app }: { app: Detail }) {
  const [form, setForm] = useState(() => toForm(app));
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  useEffect(() => setForm(toForm(app)), [app]);
  const dirty = JSON.stringify(form) !== JSON.stringify(toForm(app));

  const save = async () => {
    const e = validateForm(form);
    setErrors(e);
    if (Object.keys(e).length) return;
    setSaving(true);
    const { job_description: _jd, ...input } = formToInput(form);
    await mutate(() => api.applicationUpdate(app.id, input), t("Gespeichert"));
    setSaving(false);
  };

  return (
    <div className="space-y-5">
      <div className="grid grid-cols-4 gap-3">
        <Stat label={t("Erstellt")} value={fmtDate(app.created_at)} />
        <Stat label={t("Beworben")} value={fmtDate(app.applied_on)} />
        <Stat label={t("Nächster Termin")} value={app.next_appointment ? fmtDateTime(app.next_appointment) : "–"} />
        <Stat label={t("Offene Aufgaben")} value={String(app.open_tasks)} />
      </div>
      <ApplicationFields form={form} set={(p) => setForm((f) => ({ ...f, ...p }))} errors={errors} compact />
      {dirty && (
        <div className="sticky bottom-0 z-10 flex items-center justify-end gap-2 border-t border-line bg-nav py-3 animate-fade-in">
          <span className="mr-auto text-[0.786rem] text-warning">{t("Ungespeicherte Änderungen")}</span>
          <Button variant="ghost" onClick={() => setForm(toForm(app))}>{t("Verwerfen")}</Button>
          <Button variant="primary" loading={saving} onClick={save}>{t("Speichern")}</Button>
        </div>
      )}
      <CompanyCard companyId={app.company_id} />
    </div>
  );
}

const companyFields = () => [
  ["website", t("Website")], ["industry", t("Branche")], ["size", t("Größe")], ["location", t("Hauptsitz")],
] as const;

/** Unternehmensinformationen (gelten für alle Bewerbungen bei diesem Unternehmen). */
function CompanyCard({ companyId }: { companyId: number }) {
  const { data: company } = useData(() => api.get("company", companyId), [companyId]);
  const [values, setValues] = useState<Record<string, string>>({});
  const toValues = (c: Company) => ({ website: c.website, industry: c.industry, size: c.size, location: c.location, description: c.description, notes: c.notes });
  useEffect(() => { if (company) setValues(toValues(company)); }, [company]);
  if (!company) return null;
  const dirty = JSON.stringify(values) !== JSON.stringify(toValues(company));
  const urlError = values.website && !/^https?:\/\/\S+$/i.test(values.website) ? t("Nur http(s)-Links") : "";
  return (
    <div className="rounded-xl border border-line bg-card p-4">
      <h3 className="mb-3 flex items-center gap-2 text-[0.929rem] font-semibold"><Building2 className="size-4 text-muted" /> {t("Unternehmen: {name}", { name: company.name })}</h3>
      <div className="grid grid-cols-2 gap-x-4 gap-y-3">
        {companyFields().map(([k, label]) => (
          <Field key={k} label={label} hint={k === "website" && urlError ? <span className="text-danger">{urlError}</span> : undefined}>
            {(id) => <Input id={id} value={values[k] ?? ""} onChange={(e) => setValues({ ...values, [k]: e.target.value })} />}
          </Field>
        ))}
        <Field label={t("Beschreibung / Geschäftsmodell")} className="col-span-2">{(id) => <Textarea id={id} rows={2} value={values.description ?? ""} onChange={(e) => setValues({ ...values, description: e.target.value })} />}</Field>
        <Field label={t("Notizen zum Unternehmen")} className="col-span-2">{(id) => <Textarea id={id} rows={2} value={values.notes ?? ""} onChange={(e) => setValues({ ...values, notes: e.target.value })} />}</Field>
      </div>
      <p className="mt-2 text-[0.75rem] text-subtle">{t("Quellenbasierte Unternehmensrecherche folgt mit dem Research-Agenten (Phase 3/6).")}</p>
      {dirty && (
        <div className="mt-3 flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={() => setValues(toValues(company))}>{t("Verwerfen")}</Button>
          <Button variant="primary" size="sm" disabled={Boolean(urlError)} onClick={() => void mutate(() => api.update("company", companyId, Object.fromEntries(Object.entries(values).map(([k, v]) => [k, v.trim()]))), t("Unternehmen gespeichert"))}>{t("Speichern")}</Button>
        </div>
      )}
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line bg-card px-3 py-2.5">
      <div className="text-[0.714rem] text-subtle">{label}</div>
      <div className="mt-0.5 truncate text-[0.857rem] font-medium">{value}</div>
    </div>
  );
}

function JobTab({ app }: { app: Detail }) {
  const [text, setText] = useState(app.job_description);
  useEffect(() => setText(app.job_description), [app.job_description]);
  const dirty = text !== app.job_description;
  return (
    <div className="space-y-3">
      <p className="text-[0.786rem] text-muted">
        {t("Originaltext der Stellenanzeige. Grundlage für Matching und Job Analyst.")}
      </p>
      <Textarea value={text} onChange={(e) => setText(e.target.value)} rows={22} placeholder={t("Stellenanzeige einfügen …")} className="font-[inherit] text-[0.857rem]" />
      <div className="flex justify-end gap-2">
        <span className="mr-auto self-center text-[0.75rem] text-subtle">{t("{n} Zeichen", { n: text.length.toLocaleString(locale()) })}</span>
        <Button variant="ghost" disabled={!dirty} onClick={() => setText(app.job_description)}>{t("Verwerfen")}</Button>
        <Button variant="primary" disabled={!dirty} onClick={() => void mutate(() => api.applicationUpdate(app.id, { job_description: text }), t("Stellenanzeige gespeichert"))}>{t("Speichern")}</Button>
      </div>
      <JobAnalyst refType="application" refId={app.id} text={app.job_description} />
    </div>
  );
}

export function TaskList({ tasks, showApp }: { tasks: Task[]; showApp?: (task: Task) => string | null }) {
  const today = todayIso();
  return (
    <ul className="divide-y divide-line">
      {tasks.map((task) => {
        const overdue = !task.done && task.due_on != null && task.due_on < today;
        return (
          <li key={task.id} className="group flex items-start gap-3 py-2.5">
            <button
              type="button"
              aria-label={task.done ? t("Als offen markieren") : t("Als erledigt markieren")}
              onClick={() => void mutate(() => api.update("task", task.id, { done: !task.done }))}
              className={cn("mt-0.5 grid size-[18px] shrink-0 place-items-center rounded-md border transition-colors", task.done ? "border-success bg-success text-white" : "border-line-strong hover:border-primary")}
            >
              {task.done && <Check className="size-3" strokeWidth={3} />}
            </button>
            <div className="min-w-0 flex-1">
              <p className={cn("text-[0.857rem]", task.done && "text-subtle line-through")}>{task.title}</p>
              <p className="text-[0.75rem] text-subtle">
                {showApp?.(task) && <span>{showApp(task)} · </span>}
                {task.due_on ? <span className={cn(overdue && "text-danger")}>{t("Fällig {date} ({rel})", { date: fmtDate(task.due_on), rel: relativeDays(task.due_on) })}</span> : t("Ohne Fälligkeit")}
                {task.priority === 1 && <span className="text-danger"> · {t("Hoch")}</span>}
              </p>
            </div>
            <button type="button" aria-label={t("Aufgabe löschen")} onClick={() => void mutate(() => api.remove("task", task.id))} className="rounded p-1 text-subtle opacity-0 group-hover:opacity-100 hover:text-danger focus:opacity-100">
              <Trash2 className="size-3.5" />
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function TasksTab({ appId }: { appId: number }) {
  const { data: tasks } = useData(() => api.list("task", { application_id: appId }), [appId]);
  const [title, setTitle] = useState("");
  const [due, setDue] = useState("");
  const [prio, setPrio] = useState("2");
  const add = async () => {
    if (!title.trim()) return;
    const r = await mutate(() => api.create("task", { application_id: appId, title: title.trim(), due_on: due || null, priority: Number(prio) }));
    if (r) { setTitle(""); setDue(""); }
  };
  return (
    <div className="space-y-4">
      <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <Input value={title} onChange={(e) => setTitle(e.target.value)} placeholder={t("Neue Aufgabe, z. B. „Anschreiben finalisieren“")} aria-label={t("Aufgabe")} />
        <Input type="date" value={due} onChange={(e) => setDue(e.target.value)} className="w-40" aria-label={t("Fällig am")} />
        <Select value={prio} onChange={(e) => setPrio(e.target.value)} className="w-28" aria-label={t("Priorität")}>
          {[1, 2, 3].map((p) => <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>)}
        </Select>
        <Button type="submit" variant="primary" disabled={!title.trim()}><Plus className="size-4" /></Button>
      </form>
      {tasks && tasks.length === 0 && <EmptyState icon={<ListTodo className="size-5" />} title={t("Keine Aufgaben")}>{t("Nächste Schritte wie Unterlagen, Nachfassen oder Vorbereitung hier festhalten.")}</EmptyState>}
      {tasks && <TaskList tasks={tasks} />}
    </div>
  );
}

const kindLabel = (k: AppointmentKind) => ({ interview: t("Interview"), deadline: t("Frist"), preparation: t("Vorbereitung"), reminder: t("Erinnerung"), other: t("Sonstiges") })[k];

export function AppointmentRow({ a, sub }: { a: Appointment; sub?: string | null }) {
  const d = new Date(a.starts_at);
  return (
    <div className="flex items-center gap-3 py-2.5">
      <div className="grid w-12 shrink-0 place-items-center rounded-xl bg-ai/12 py-1.5 text-ai">
        <span className="text-[0.643rem] uppercase">{d.toLocaleDateString(locale(), { month: "short" })}</span>
        <span className="text-[1.071rem] leading-none font-semibold">{d.getDate()}</span>
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate text-[0.857rem] font-medium">{a.title}</p>
        <p className="truncate text-[0.75rem] text-subtle">
          {kindLabel(a.kind)} · {d.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" })}
          {a.location && ` · ${a.location}`}{sub && ` · ${sub}`}
        </p>
      </div>
    </div>
  );
}

function AppointmentsTab({ appId }: { appId: number }) {
  const { data: appts } = useData(() => api.list("appointment", { application_id: appId }), [appId]);
  const [dialog, setDialog] = useState<AppointmentDraft | null>(null);
  return (
    <div className="space-y-4">
      <div className="flex justify-end"><Button variant="primary" onClick={() => setDialog(emptyAppointment({ application_id: appId }))}><Plus className="size-4" /> {t("Termin hinzufügen")}</Button></div>
      {appts && appts.length === 0 && <EmptyState icon={<CalendarClock className="size-5" />} title={t("Keine Termine")} />}
      <div className="divide-y divide-line">
        {appts?.map((a) => (
          <button key={a.id} type="button" className="block w-full rounded-lg text-left hover:bg-hover/50" onClick={() => !a.read_only && setDialog(fromAppointment(a))}>
            <AppointmentRow a={a} sub={a.prep_minutes ? t("{n} Min. Vorbereitung", { n: a.prep_minutes }) : a.source === "email" ? t("aus E-Mail") : null} />
          </button>
        ))}
      </div>
      <p className="text-[0.75rem] text-subtle">{t("Alle Termine erscheinen auch im Kalender (Monat/Woche/Tag/Liste) mit Konfliktprüfung und ICS-Export.")}</p>
      {dialog && <AppointmentDialog open initial={dialog} onClose={() => setDialog(null)} />}
    </div>
  );
}

function MailsTab({ appId }: { appId: number }) {
  const mails = useData(() => api.inboxList({ application_id: appId, limit: 100 }), [appId]);
  const drafts = useData(() => api.draftsList({ applicationId: appId }), [appId]);
  const accounts = useData(() => mailAccounts(), []);
  const navigate = useApp((s) => s.navigate);
  const followups = drafts.data?.filter((d) => d.reply_to_email_id == null) ?? [];
  return (
    <div className="space-y-4" data-testid="application-mails">
      <div className="flex items-center gap-2">
        <p className="flex-1 text-[0.786rem] text-muted">{t("Zugeordnete E-Mails (Gmail, GMX/WEB.DE oder Import). Zuordnung und Antworten in der Inbox.")}</p>
        <Button size="sm" onClick={() => void createFromTemplate("followup", null, appId)}><Mail className="size-4" />{t("Nachfass-E-Mail entwerfen")}</Button>
      </div>
      {mails.data?.length === 0 && <EmptyState icon={<Mail className="size-5" />} title={t("Keine E-Mails zugeordnet")} />}
      <div className="divide-y divide-line">
        {mails.data?.map((m) => (
          <button key={m.id} type="button" onClick={() => navigate("inbox")} className="flex w-full items-center gap-3 py-2 text-left text-[0.857rem] hover:bg-hover/50">
            <span className="w-20 shrink-0 text-[0.75rem] text-subtle">{fmtDate(m.received_at)}</span>
            <span className="flex-1 truncate">{m.subject}</span>
            <Badge color={CATEGORY[m.category].color}>{CATEGORY[m.category].label}</Badge>
          </button>
        ))}
      </div>
      {followups.map((d) => <DraftEditor key={d.id} draft={d} via={sendVia(accounts.data)} intent="followup" />)}
    </div>
  );
}

function NotesTab({ appId }: { appId: number }) {
  const { data: notes } = useData(() => api.list("note", { application_id: appId }), [appId]);
  const [body, setBody] = useState("");
  const add = async () => {
    if (!body.trim()) return;
    const r = await mutate(() => api.create("note", { application_id: appId, body: body.trim() }));
    if (r) setBody("");
  };
  return (
    <div className="space-y-4">
      <div className="space-y-2">
        <Textarea value={body} onChange={(e) => setBody(e.target.value)} placeholder={t("Notiz, z. B. Gesprächseindrücke, Gehaltsrahmen, Rückfragen …")} rows={3}
          onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) void add(); }} aria-label={t("Neue Notiz")} />
        <div className="flex justify-end"><Button variant="primary" size="sm" disabled={!body.trim()} onClick={add}>{t("Notiz speichern")} <span className="text-white/60">{t("Strg+Enter")}</span></Button></div>
      </div>
      {notes && notes.length === 0 && <EmptyState icon={<StickyNote className="size-5" />} title={t("Noch keine Notizen")} />}
      {notes?.map((n) => (
        <div key={n.id} className="group rounded-xl border border-line bg-card p-3.5">
          <div className="mb-1.5 flex items-center justify-between text-[0.75rem] text-subtle">
            {fmtDateTime(n.created_at)}
            <button type="button" aria-label={t("Notiz löschen")} onClick={() => void mutate(() => api.remove("note", n.id))} className="opacity-0 group-hover:opacity-100 hover:text-danger focus:opacity-100"><Trash2 className="size-3.5" /></button>
          </div>
          <p className="text-[0.857rem] whitespace-pre-wrap">{n.body}</p>
        </div>
      ))}
    </div>
  );
}

const sourceLabel = (k: "manual" | "rule" | "workflow" | "import") => ({ manual: t("manuell"), rule: t("Regel"), workflow: t("Workflow"), import: t("Import") })[k];

/** Ereignisse mit eigenem Datum (Schnellbearbeitung, Excel) liegen auf 12:00 UTC → nur das Datum zeigen. */
const dayOnly = (at: string) => at.endsWith("T12:00:00.000Z");

function HistoryTab({ appId }: { appId: number }) {
  const { data: hist } = useData(() => api.list("status_history", { application_id: appId }), [appId]);
  const [editing, setEditing] = useState<number | null>(null);
  if (!hist) return <Spinner />;
  const setDate = async (id: number, date: string) => {
    setEditing(null);
    if (date) await mutate(() => api.statusHistorySetDate(id, date), t("Datum geändert"));
  };
  return (
    <ol className="relative ml-2 border-l border-line-strong">
      {[...hist].reverse().map((h) => {
        const to = statusMeta(h.to_status);
        return (
          <li key={h.id} className="mb-5 ml-5">
            <span className="absolute -left-[5px] mt-1.5 size-2.5 rounded-full ring-4 ring-nav" style={{ background: to.color }} />
            <p className="text-[0.857rem]">
              {h.from_status ? <>{statusMeta(h.from_status).label} → <b style={{ color: to.color }}>{to.label}</b></> : <>{t("Angelegt als")} <b style={{ color: to.color }}>{to.label}</b></>}
            </p>
            <p className="flex items-center gap-1 text-[0.75rem] text-subtle">
              {editing === h.id ? (
                <Input type="date" autoFocus defaultValue={h.changed_at.slice(0, 10)} max={todayIso()} className="h-7 w-36 text-[0.75rem]" aria-label={t("Datum des Statuswechsels")}
                  onBlur={(e) => void setDate(h.id, e.target.value !== h.changed_at.slice(0, 10) ? e.target.value : "")}
                  onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); if (e.key === "Escape") setEditing(null); }} />
              ) : (
                <button type="button" className="hover:text-fg hover:underline" title={t("Datum ändern")} onClick={() => setEditing(h.id)} data-testid="history-date">
                  {dayOnly(h.changed_at) ? fmtDate(h.changed_at) : fmtDateTime(h.changed_at)}
                </button>
              )}
              · {sourceLabel(h.source)}
            </p>
            {h.note && h.note !== "Bewerbung angelegt" && <p className="mt-1 text-[0.786rem] text-muted">{h.note}</p>}
          </li>
        );
      })}
    </ol>
  );
}
