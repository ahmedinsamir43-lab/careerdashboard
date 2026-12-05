import { lazy, Suspense, useMemo, useState } from "react";
import { CircleCheck, CircleX, Copy, FileText, Hourglass, MoreHorizontal, Pencil, Play, Plus, RotateCcw, ShieldCheck, Sparkles, Trash2, TriangleAlert, Workflow } from "lucide-react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { WfCatalog, WfNodeType, WfRefType, WorkflowRow } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate } from "@/store";
import { Badge, Button, Card, CardHeader, Dialog, EmptyState, Field, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select, Spinner, Switch, Tabs, Textarea } from "@/components/ui";
import { SearchMonitorView } from "./SearchMonitor";
import { RunsView } from "./Runs";
import { REF_LABEL, RUN_STATUS, triggerLabel } from "./wf";
import { useWorkflows } from "./store";
import { t } from "@/lib/i18n";

// React Flow wird nur für den Editor geladen (Lazy Loading, 8-GB-Regel)
const WorkflowEditor = lazy(() => import("./WorkflowEditor").then((m) => ({ default: m.WorkflowEditor })));

type Tab = "workflows" | "runs" | "approvals" | "monitor";

/** Workflow Center (Phase 5): Workflows, Läufe, Freigaben sowie Suchmonitor & KI-Warteschlange. */
export function WorkflowCenter() {
  const [tab, setTab] = useState<Tab>("workflows");
  const [editing, setEditing] = useState<WorkflowRow | "new" | null>(null);
  const [runFilter, setRunFilter] = useState<number | null>(null);
  const [openRun, setOpenRun] = useState<number | null>(null);
  const catalog = useData(() => api.workflowCatalog(), []);
  const stats = useWorkflows((s) => s.stats);

  if (editing && catalog.data) {
    return (
      <Suspense fallback={<div className="grid h-full place-items-center"><Spinner /></div>}>
        <WorkflowEditor workflow={editing === "new" ? null : editing} catalog={catalog.data} onClose={() => setEditing(null)} />
      </Suspense>
    );
  }

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mb-5 flex flex-wrap items-end gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[1.5rem] font-semibold tracking-tight">Workflow Center</h1>
          <p className="text-[0.857rem] text-muted">
            {t("Automatisierte Abläufe mit Auslösern, Bedingungen, KI-Agenten, Freigaben und Aktionen. Ausführung lokal, nacheinander und nur bei geöffneter App; nichts wird ohne Ihre Freigabe versendet.")}
          </p>
        </div>
        {stats && (
          <div className="flex gap-2 text-[0.786rem]" data-testid="wf-stats">
            <Badge>{t("{n} aktiv", { n: stats.enabled })}</Badge>
            {stats.running > 0 && <Badge color="var(--c-primary)">{t("{n} laufen", { n: stats.running })}</Badge>}
            {stats.waiting > 0 && <Badge color="var(--c-warning)">{t("{n} warten", { n: stats.waiting })}</Badge>}
            {stats.errors_24h > 0 && <Badge color="var(--c-danger)">{t("{n} Fehler (24 h)", { n: stats.errors_24h })}</Badge>}
          </div>
        )}
      </div>
      <Tabs<Tab>
        className="mb-5"
        value={tab}
        onChange={setTab}
        items={[
          { id: "workflows", label: "Workflows" },
          { id: "runs", label: t("Läufe & Monitoring") },
          { id: "approvals", label: <>{t("Freigaben")}{stats?.approvals ? <span className="rounded-full bg-warning px-1.5 text-[0.643rem] font-semibold text-white">{stats.approvals}</span> : null}</> },
          { id: "monitor", label: t("Suchmonitor & KI") },
        ]}
      />
      {tab === "workflows" && (
        <WorkflowList
          catalog={catalog.data}
          onEdit={setEditing}
          onShowRuns={(id) => {
            setRunFilter(id);
            setOpenRun(null);
            setTab("runs");
          }}
          onStarted={(run) => {
            setRunFilter(null);
            setOpenRun(run);
            setTab("runs");
          }}
        />
      )}
      {tab === "runs" && <RunsView catalog={catalog.data} workflowId={runFilter} onClearFilter={() => setRunFilter(null)} selected={openRun} onSelect={setOpenRun} />}
      {tab === "approvals" && <ApprovalsView onOpenRun={(id) => { setOpenRun(id); setTab("runs"); }} />}
      {tab === "monitor" && <SearchMonitorView />}
    </div>
  );
}

// ----------------------------------------------------------------------------- Liste

function WorkflowList({ catalog, onEdit, onShowRuns, onStarted }: { catalog?: WfCatalog; onEdit: (w: WorkflowRow | "new") => void; onShowRuns: (id: number) => void; onStarted: (run: number) => void }) {
  const list = useData(() => api.workflowList(), []);
  const report = useData(() => api.workflowReportLatest(), []);
  const [starting, setStarting] = useState<WorkflowRow | null>(null);
  const types = useMemo(() => new Map((catalog?.nodes ?? []).map((nt) => [nt.key, nt])), [catalog]);

  return (
    <div className="grid gap-4 xl:grid-cols-[1fr_340px]">
      <div className="space-y-3" data-testid="workflow-list">
        <div className="flex items-center gap-2">
          <h2 className="flex-1 text-[1rem] font-semibold">Workflows</h2>
          <Button onClick={() => onEdit("new")} disabled={!catalog?.nodes.length}><Plus className="size-4" />{t("Neuer Workflow")}</Button>
        </div>
        {list.loading && !list.data ? (
          <Spinner />
        ) : !list.data?.length ? (
          <EmptyState icon={<Workflow />} title={t("Keine Workflows")}>{t("Workflows stehen nur in der Desktop-App zur Verfügung.")}</EmptyState>
        ) : (
          list.data.map((w) => <WorkflowCard key={w.id} w={w} types={types} onEdit={() => onEdit(w)} onRun={() => setStarting(w)} onShowRuns={() => onShowRuns(w.id)} />)
        )}
      </div>
      <div className="space-y-4">
        <Card>
          <CardHeader title="Daily Briefing" icon={<FileText className="size-4" />} subtitle={report.data ? `${report.data.workflow} · ${fmtDateTime(report.data.finished_at ?? "")}` : undefined} />
          <div className="px-5 pb-5" data-testid="briefing">
            {report.data ? (
              <pre className="max-h-80 overflow-y-auto whitespace-pre-wrap font-sans text-[0.786rem] text-muted">{report.data.text}</pre>
            ) : (
              <p className="text-[0.857rem] text-muted">{t("Noch kein Briefing erstellt. Aktivieren Sie „Daily Briefing“ oder starten Sie es manuell.")}</p>
            )}
          </div>
        </Card>
        <Card>
          <CardHeader title={t("Schutzmechanismen")} icon={<ShieldCheck className="size-4" />} />
          <ul className="space-y-1.5 px-5 pb-5 text-[0.786rem] text-muted">
            <li>{t("Keine Kreise im Graphen; Ketten über Workflows hinweg max. {n} Stufen.", { n: catalog?.max_depth ?? 3 })}</li>
            <li>{t("Höchstens {n} automatische Läufe je Workflow und Stunde.", { n: catalog?.max_runs_per_hour ?? 30 })}</li>
            <li>{t("Jedes Ereignis startet einen Workflow nur einmal; Aktionen werden bei Wiederaufnahme nicht doppelt ausgeführt.")}</li>
            <li>{t("E-Mails werden nur als Entwurf angelegt – Versand ausschließlich nach Freigabe im Posteingang.")}</li>
            <li>{t("Unterbrochene Läufe werden nach einem Neustart fortgesetzt.")}</li>
          </ul>
        </Card>
      </div>
      {starting && <RunDialog w={starting} types={types} onClose={() => setStarting(null)} onStarted={onStarted} />}
    </div>
  );
}

function WorkflowCard({ w, types, onEdit, onRun, onShowRuns }: { w: WorkflowRow; types: Map<string, WfNodeType>; onEdit: () => void; onRun: () => void; onShowRuns: () => void }) {
  const ai = w.graph.nodes.some((n) => types.get(n.type)?.uses_ai && types.get(n.type)?.phase == null);
  const st = w.last_status ? RUN_STATUS[w.last_status] : null;
  return (
    <Card className="p-4" data-testid={`workflow-${w.builtin_key ?? w.id}`}>
      <div className="flex items-start gap-3">
        <Switch checked={w.enabled} label={t("{name} aktivieren", { name: w.name })} onChange={(v) => void mutate(() => api.workflowSetEnabled(w.id, v), v ? t("Workflow aktiviert") : t("Workflow deaktiviert"))} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-medium" data-i18n="core">{w.name}</span>
            {w.builtin_key && <Badge>{t("Vorlage")}</Badge>}
            <Badge color="var(--c-primary)">{triggerLabel(w.trigger_kind)}</Badge>
            {ai && <Badge color="var(--c-ai)"><Sparkles className="size-3" />{t("KI")}</Badge>}
          </div>
          {w.description && <p className="mt-0.5 text-[0.786rem] text-muted" data-i18n="core">{w.description}</p>}
          <p className="mt-1 text-[0.714rem] text-subtle">
            {t("{n} Schritte · {m} Läufe", { n: w.graph.nodes.length, m: w.run_count })}{w.active_runs > 0 && t(" · {n} aktiv", { n: w.active_runs })}
            {w.last_run_at && t(" · zuletzt {d}", { d: fmtDateTime(w.last_run_at) })}
            {st && <> · <span style={{ color: st.color }}>{st.label}</span></>}
          </p>
          {w.warnings.length > 0 && (
            <p className="mt-1 flex items-start gap-1 text-[0.714rem] text-subtle"><TriangleAlert className="mt-0.5 size-3 shrink-0" />{w.warnings.join(" · ")}</p>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <Button size="sm" variant="ghost" onClick={onRun}><Play className="size-3.5" />{t("Starten")}</Button>
          <Button size="sm" variant="ghost" onClick={onEdit}><Pencil className="size-3.5" />{t("Bearbeiten")}</Button>
          <Menu>
            <MenuTrigger asChild>
              <Button size="icon" variant="ghost" aria-label={t("Weitere Aktionen")}><MoreHorizontal className="size-4" /></Button>
            </MenuTrigger>
            <MenuContent>
              <MenuItem onSelect={onShowRuns}><Hourglass className="size-3.5" />{t("Läufe anzeigen")}</MenuItem>
              <MenuItem onSelect={() => void mutate(() => api.workflowDuplicate(w.id), t("Kopie angelegt (deaktiviert)"))}><Copy className="size-3.5" />{t("Duplizieren")}</MenuItem>
              {w.builtin_key && <MenuItem onSelect={() => void mutate(() => api.workflowReset(w.id), t("Auf Vorlage zurückgesetzt"))}><RotateCcw className="size-3.5" />{t("Auf Vorlage zurücksetzen")}</MenuItem>}
              {!w.builtin_key && (
                <>
                  <MenuSeparator />
                  <MenuItem danger onSelect={() => void mutate(() => api.workflowDelete(w.id), t("Workflow gelöscht"))}><Trash2 className="size-3.5" />{t("Löschen")}</MenuItem>
                </>
              )}
            </MenuContent>
          </Menu>
        </div>
      </div>
    </Card>
  );
}

// ----------------------------------------------------------------------------- Manueller Start

/** Benötigter Bezug eines Workflows (aus Auslöser und Knoten), damit ein manueller Lauf sinnvoll ist */
function neededRef(w: WorkflowRow, types: Map<string, WfNodeType>): WfRefType {
  const byTrigger: Record<string, WfRefType> = { application_created: "application", status_changed: "application", job_found: "job", email_received: "email", appointment_created: "appointment" };
  const tk = w.trigger_kind.replace(/^trigger\./, "");
  if (byTrigger[tk]) return byTrigger[tk];
  const needs = w.graph.nodes.map((n) => types.get(n.type)?.needs ?? "").filter(Boolean).join("|");
  return needs.includes("application") ? "application" : needs.includes("email") ? "email" : needs.includes("job") ? "job" : needs.includes("appointment") ? "appointment" : "";
}

function RunDialog({ w, types, onClose, onStarted }: { w: WorkflowRow; types: Map<string, WfNodeType>; onClose: () => void; onStarted: (run: number) => void }) {
  const [refType, setRefType] = useState<WfRefType>(() => neededRef(w, types));
  const [refId, setRefId] = useState<number | null>(null);
  const options = useData(async (): Promise<{ id: number; label: string }[]> => {
    switch (refType) {
      case "application":
        return (await api.applicationOverview(false)).map((a) => ({ id: a.id, label: `${a.position} · ${a.company_name}` }));
      case "job":
        return (await api.discoveryFeed({ state: "active", limit: 100 })).map((j) => ({ id: j.id, label: `${j.title} · ${j.company}` }));
      case "email":
        return (await api.inboxList({ limit: 100 })).map((e) => ({ id: e.id, label: `${e.subject} (${e.from_name || e.from_addr})` }));
      case "appointment":
        return (await api.list("appointment")).map((a) => ({ id: a.id, label: `${a.title} · ${a.starts_at.replace("T", " ")}` }));
      default:
        return [];
    }
  }, [refType]);
  const chosen = refType === "" || refId != null;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t("„{name}“ starten", { name: w.name })}
      description={t("Manueller Lauf – unabhängig davon, ob der Workflow aktiviert ist. Aktionen werden wie bei einem automatischen Lauf ausgeführt (E-Mails nur als Entwurf).")}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>{t("Abbrechen")}</Button>
          <Button
            disabled={!chosen}
            onClick={() =>
              void mutate(() => api.workflowRun(w.id, refType, refId), t("Lauf gestartet")).then((run) => {
                if (run != null) {
                  onClose();
                  onStarted(run);
                }
              })
            }
          >
            <Play className="size-4" />{t("Starten")}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <Field label={t("Bezug")}>
          {(id) => (
            <Select id={id} value={refType} onChange={(e) => { setRefType(e.target.value as WfRefType); setRefId(null); }}>
              <option value="">{t("ohne Bezug")}</option>
              {Object.entries(REF_LABEL).map(([k, l]) => <option key={k} value={k}>{l}</option>)}
            </Select>
          )}
        </Field>
        {refType && (
          <Field label={REF_LABEL[refType]} hint={options.data && !options.data.length ? t("Keine Einträge vorhanden") : undefined}>
            {(id) => (
              <Select id={id} value={refId ?? ""} onChange={(e) => setRefId(e.target.value ? Number(e.target.value) : null)}>
                <option value="">{t("– auswählen –")}</option>
                {(options.data ?? []).map((o) => <option key={o.id} value={o.id}>{o.label}</option>)}
              </Select>
            )}
          </Field>
        )}
        {refType === "" && neededRef(w, types) !== "" && (
          <p className="flex items-start gap-1.5 text-[0.786rem] text-warning"><TriangleAlert className="mt-0.5 size-3.5 shrink-0" />{t("Einige Schritte benötigen einen Bezug und schlagen ohne ihn fehl.")}</p>
        )}
      </div>
    </Dialog>
  );
}

// ----------------------------------------------------------------------------- Freigaben

function ApprovalsView({ onOpenRun }: { onOpenRun: (id: number) => void }) {
  const list = useData(() => api.workflowApprovals(), []);
  const [notes, setNotes] = useState<Record<string, string>>({});
  if (!list.data?.length) {
    return <EmptyState icon={<ShieldCheck />} title={t("Keine offenen Freigaben")}>{t("Workflows mit einem Freigabe-Schritt warten hier auf Ihre Entscheidung.")}</EmptyState>;
  }
  return (
    <ul className="space-y-3" data-testid="approvals">
      {list.data.map((a) => {
        const key = `${a.run_id}:${a.node_id}`;
        return (
          <li key={key}>
            <Card className="p-4">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-medium">{String(a.message || t("Freigabe erforderlich"))}</span>
                <span className="ml-auto text-[0.714rem] text-subtle">{t("seit {d}", { d: fmtDateTime(a.since) })}</span>
              </div>
              <p className="mt-0.5 text-[0.786rem] text-muted">
                {a.workflow}
                {a.ref_label && <> · {a.ref_type ? `${REF_LABEL[a.ref_type]}: ` : ""}{a.ref_label}</>} ·{" "}
                <button type="button" className="text-primary hover:underline" onClick={() => onOpenRun(a.run_id)}>{t("Lauf #{id} ansehen", { id: a.run_id })}</button>
              </p>
              <div className="mt-3 flex flex-wrap items-end gap-2">
                <Textarea rows={1} className="min-w-60 flex-1" placeholder={t("Notiz (optional)")} value={notes[key] ?? ""} onChange={(e) => setNotes({ ...notes, [key]: e.target.value })} aria-label={t("Notiz zur Entscheidung")} />
                <Button variant="ghost" onClick={() => void mutate(() => api.workflowDecide(a.run_id, a.node_id, false, notes[key]), t("Abgelehnt"))}><CircleX className="size-4" />{t("Ablehnen")}</Button>
                <Button onClick={() => void mutate(() => api.workflowDecide(a.run_id, a.node_id, true, notes[key]), t("Freigegeben"))}><CircleCheck className="size-4" />{t("Freigeben")}</Button>
              </div>
            </Card>
          </li>
        );
      })}
    </ul>
  );
}
