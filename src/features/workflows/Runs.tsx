import { useEffect, useMemo } from "react";
import { CircleCheck, CircleX, Clock, ExternalLink, Square, X } from "lucide-react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { WfCatalog, WfEffect, WfRun, WfRunDetail } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, EmptyState, Progress, Spinner, cn } from "@/components/ui";
import { EFFECT_LABEL, REF_LABEL, RUN_STATUS, STEP_STATUS, triggerLabel, branchLabel, fmtDuration, runtimeMs } from "./wf";

const active = (r: Pick<WfRun, "status">) => r.status === "queued" || r.status === "running" || r.status === "waiting";

/** Monitoring (W5): Läufe mit Status, aktuellem Schritt, Agent/Modell, Laufzeit, Kosten, Protokoll und Zwischenergebnissen. */
export function RunsView({ catalog, workflowId, onClearFilter, selected, onSelect }: {
  catalog?: WfCatalog; workflowId: number | null; onClearFilter: () => void; selected: number | null; onSelect: (id: number | null) => void;
}) {
  const runs = useData(() => api.workflowRuns(workflowId, 100), [workflowId]);
  useEffect(() => {
    if (selected == null && runs.data?.length) onSelect(runs.data[0].id);
  }, [selected, runs.data, onSelect]);

  return (
    <div className="grid gap-4 lg:grid-cols-[minmax(300px,380px)_1fr]">
      <Card className="self-start">
        <CardHeader title="Läufe" icon={<Clock className="size-4" />}
          action={workflowId != null ? <Button size="sm" variant="ghost" onClick={onClearFilter}><X className="size-3.5" />Filter</Button> : null} />
        <div className="max-h-[70vh] overflow-y-auto px-3 pb-3" data-testid="wf-runs">
          {!runs.data?.length ? (
            <p className="px-2 pb-2 text-[0.857rem] text-muted">Noch keine Läufe.</p>
          ) : (
            <ul className="space-y-1">
              {runs.data.map((r) => {
                const st = RUN_STATUS[r.status];
                return (
                  <li key={r.id}>
                    <button type="button" onClick={() => onSelect(r.id)}
                      className={cn("w-full rounded-lg border px-3 py-2 text-left text-[0.786rem] transition-colors", selected === r.id ? "border-primary bg-primary/10" : "border-line hover:bg-hover")}>
                      <div className="flex items-center gap-2">
                        <span className="min-w-0 flex-1 truncate font-medium">{r.workflow}</span>
                        <Badge color={st.color}>{r.approval_pending ? "Freigabe offen" : st.label}</Badge>
                      </div>
                      <div className="mt-0.5 flex gap-2 text-subtle">
                        <span>#{r.id}</span>
                        <span>{triggerLabel(r.trigger)}</span>
                        <span>{r.steps_done}/{r.steps_total} Schritte</span>
                        <span className="ml-auto">{fmtDateTime(r.created_at)}</span>
                      </div>
                      {r.error && <p className="mt-0.5 truncate text-danger" title={r.error}>{r.error}</p>}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </Card>
      {selected != null ? <RunDetail id={selected} catalog={catalog} /> : <EmptyState title="Kein Lauf ausgewählt" />}
    </div>
  );
}

function RunDetail({ id, catalog }: { id: number; catalog?: WfCatalog }) {
  const run = useData(() => api.workflowRunDetail(id), [id]);
  const types = useMemo(() => new Map((catalog?.nodes ?? []).map((t) => [t.key, t])), [catalog]);
  const r = run.data;
  if (run.error) return <Card className="p-5 text-[0.857rem] text-danger">{run.error}</Card>;
  if (!r || r.id !== id) return <div className="grid place-items-center p-8"><Spinner /></div>;
  const st = RUN_STATUS[r.status];
  const nodes = new Map((r.graph?.nodes ?? []).map((n) => [n.id, n]));
  const name = (nodeId: string) => {
    const n = nodes.get(nodeId);
    return n?.label || types.get(n?.type ?? "")?.name || nodeId;
  };
  // Noch nicht erreichte Knoten (in Graph-Reihenfolge) als „ausstehend“ anzeigen
  const pending = (r.graph?.nodes ?? []).filter((n) => !r.steps.some((s) => s.node_id === n.id));
  const cost = r.steps.reduce((a, s) => a + (s.cost_eur ?? 0), 0);
  const aiSteps = r.steps.filter((s) => s.ai_job_id != null);

  return (
    <Card data-testid="wf-run-detail">
      <div className="flex flex-wrap items-start gap-3 border-b border-line px-5 py-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-[1rem] font-semibold">{r.workflow}</h3>
            <span className="text-[0.786rem] text-subtle">Lauf #{r.id}</span>
            <Badge color={st.color} data-testid="wf-run-status">{st.label}</Badge>
            {r.depth > 0 && <Badge>Kettenstufe {r.depth}</Badge>}
          </div>
          <p className="mt-1 text-[0.786rem] text-muted">
            Auslöser: {triggerLabel(r.trigger)}
            {r.ref_type && <> · {REF_LABEL[r.ref_type]}: {r.ref_label || `#${r.ref_id}`}</>}
          </p>
          <p className="mt-0.5 text-[0.714rem] text-subtle">
            angelegt {fmtDateTime(r.created_at)}
            {r.started_at && <> · Laufzeit {fmtDuration(runtimeMs(r.started_at, r.finished_at))}{!r.finished_at && " (bisher)"}</>}
            {aiSteps.length > 0 && <> · KI-Kosten {cost.toLocaleString("de-DE", { style: "currency", currency: "EUR" })} (lokales Modell, gemessen)</>}
          </p>
        </div>
        {active(r) && (
          <Button variant="danger" size="sm" onClick={() => void mutate(() => api.workflowCancel(r.id), "Lauf abgebrochen")}><Square className="size-3.5" />Abbrechen</Button>
        )}
      </div>
      {active(r) && <Progress className="mx-5 mt-3" value={r.steps_total ? r.steps_done / r.steps_total : 0} />}
      {r.error && <p className="mx-5 mt-3 rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-[0.786rem] text-danger">{r.error}</p>}

      <ol className="space-y-2 px-5 py-4" data-testid="wf-steps">
        {r.steps.map((s) => {
          const ss = STEP_STATUS[s.status];
          const t = types.get(s.node_type);
          const out = s.output && Object.keys(s.output).filter((k) => !k.startsWith("_")).length ? s.output : null;
          return (
            <li key={s.node_id} className="rounded-lg border border-line p-3 text-[0.786rem]" data-testid={`wf-step-${s.node_id}`}>
              <div className="flex flex-wrap items-center gap-2">
                {s.status === "ok" ? <CircleCheck className="size-3.5 text-success" /> : s.status === "error" ? <CircleX className="size-3.5 text-danger" /> : <span className="size-2 rounded-full" style={{ background: ss.color }} />}
                <span className="font-medium">{name(s.node_id)}</span>
                <span className="text-subtle">{t?.name !== name(s.node_id) ? t?.name : null}</span>
                <Badge color={ss.color}>{ss.label}</Badge>
                {s.output?._branch != null && <Badge>Zweig: {branchLabel(String(s.output._branch))}</Badge>}
                <span className="ml-auto text-subtle">{fmtDuration(runtimeMs(s.started_at, s.finished_at))}</span>
              </div>
              {s.message && <p className="mt-1 whitespace-pre-wrap text-muted">{s.message}</p>}
              {s.ai_job_id != null && (
                <p className="mt-1 text-subtle">
                  KI-Auftrag #{s.ai_job_id} · Modell {s.model ?? "–"} · {s.ai_status ?? "–"}
                  {s.duration_ms != null && ` · ${fmtDuration(s.duration_ms)}`}
                  {s.cost_eur != null && ` · ${s.cost_eur.toLocaleString("de-DE", { style: "currency", currency: "EUR" })}`}
                </p>
              )}
              {out && (
                <details className="mt-1.5">
                  <summary className="cursor-pointer text-subtle hover:text-fg">Zwischenergebnis</summary>
                  <pre className="mt-1 max-h-56 overflow-auto rounded bg-bg/50 p-2 font-mono text-[0.714rem] text-muted">{JSON.stringify(out, null, 2).slice(0, 6000)}</pre>
                </details>
              )}
            </li>
          );
        })}
        {pending.map((n) => (
          <li key={n.id} className="rounded-lg border border-dashed border-line px-3 py-2 text-[0.786rem] text-subtle">
            {name(n.id)} · {r.status === "ok" || r.status === "error" || r.status === "cancelled" ? "nicht ausgeführt" : "ausstehend"}
          </li>
        ))}
      </ol>

      {r.effects.length > 0 && (
        <div className="border-t border-line px-5 py-4">
          <h4 className="mb-2 text-[0.786rem] font-medium text-muted">Angelegt durch diesen Lauf</h4>
          <ul className="space-y-1" data-testid="wf-effects">
            {r.effects.map((e) => <EffectLink key={`${e.node_id}-${e.entity}`} e={e} step={name(e.node_id)} />)}
          </ul>
        </div>
      )}
    </Card>
  );
}

function EffectLink({ e, step }: { e: WfEffect; step: string }) {
  const { navigate, openDocument, openDetail } = useApp.getState();
  const go = () => {
    if (e.entity === "document") openDocument(e.entity_id);
    else if (e.entity === "email_draft") navigate("inbox");
    else if (e.entity === "appointment") navigate("calendar");
    else if (e.entity === "application") openDetail(e.entity_id);
    else navigate("dashboard");
  };
  return (
    <li className="flex items-center gap-2 text-[0.786rem]">
      <Badge>{EFFECT_LABEL[e.entity] ?? e.entity}</Badge>
      <span className="text-muted">#{e.entity_id} · {step}</span>
      <button type="button" className="ml-auto flex items-center gap-1 text-primary hover:underline" onClick={go}>öffnen<ExternalLink className="size-3" /></button>
    </li>
  );
}

export type { WfRunDetail };
