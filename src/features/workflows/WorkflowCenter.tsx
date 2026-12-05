import { Activity, CircleCheck, CircleX, Clock, Mail, Play, Square, TriangleAlert, Workflow } from "lucide-react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { SearchRun } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, EmptyState, Progress, Spinner, cn } from "@/components/ui";
import { SOURCE_SHORT, scoreColor } from "@/features/discovery/DiscoveryPage";
import { useMonitor } from "@/features/discovery/monitor";
import { parseList } from "@/features/discovery/titles";
import { AiQueueCard } from "@/features/ai/components";

const RUN_STATUS: Record<SearchRun["status"], { label: string; color: string }> = {
  running: { label: "läuft", color: "var(--c-primary)" },
  ok: { label: "erfolgreich", color: "var(--c-success)" },
  partial: { label: "teilweise", color: "var(--c-warning)" },
  error: { label: "Fehler", color: "var(--c-danger)" },
  cancelled: { label: "abgebrochen", color: "var(--c-subtle)" },
};
const SRC_STATUS: Record<string, string> = { ok: "var(--c-success)", error: "var(--c-danger)", blocked: "var(--c-danger)", skipped: "var(--c-subtle)", idle: "var(--c-subtle)" };
const TRIGGER: Record<string, string> = { manual: "manuell", schedule: "geplant", import: "Import" };
const SCHEDULE: Record<string, string> = { manual: "manuell", daily: "täglich", weekly: "wöchentlich" };

/** Workflow Center: Suchmonitor (Job Discovery) und KI-Warteschlange (Phase 3). Weitere Workflows folgen mit Phase 5. */
export function WorkflowCenter() {
  const { running, log, notifications, clearNotifications } = useMonitor();
  const runs = useData(() => api.discoveryRuns(30), []);
  const sources = useData(() => api.discoverySources(), []);
  const profiles = useData(() => api.list("search_profile"), []);
  const navigate = useApp((s) => s.navigate);
  const current = log[log.length - 1];
  const progress = current && current.total ? current.step / current.total : 0;

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mb-5">
        <h1 className="text-[1.5rem] font-semibold tracking-tight">Workflow Center</h1>
        <p className="text-[0.857rem] text-muted">Suchmonitor für Job Discovery und lokale KI-Warteschlange. Läufe und KI-Aufträge sind sequenziell; geplante Läufe finden nur bei geöffneter App statt.</p>
      </div>
      <div className="grid gap-4 xl:grid-cols-[1.4fr_1fr]">
        <Card>
          <CardHeader title="Suchmonitor" icon={<Activity className="size-4" />}
            action={running ? <Button variant="danger" size="sm" onClick={() => void mutate(() => api.discoveryCancel(), "Abbruch angefordert")}><Square className="size-3.5" />Abbrechen</Button> : null} />
          <div className="space-y-3 px-5 pb-5" data-testid="search-monitor">
            {running ? (
              <>
                <div className="flex items-center gap-2 text-[0.857rem]"><Spinner />{current?.message ?? "Suchlauf läuft …"}</div>
                <Progress value={progress} />
              </>
            ) : (
              <p className="text-[0.857rem] text-muted">Kein Suchlauf aktiv.</p>
            )}
            {log.length > 0 && (
              <ol className="max-h-48 space-y-0.5 overflow-y-auto rounded-lg bg-bg/40 p-2 font-mono text-[0.75rem] text-muted">
                {log.map((l, i) => <li key={i} className={cn(l.phase === "error" && "text-danger")}>{l.message}</li>)}
              </ol>
            )}
            <div>
              <h4 className="mb-1.5 text-[0.786rem] font-medium text-muted">Suchprofile & Zeitplan</h4>
              {!profiles.data?.length ? (
                <p className="text-[0.786rem] text-subtle">Keine Suchprofile. <button type="button" className="text-primary hover:underline" onClick={() => navigate("discovery")}>In Job Discovery anlegen</button></p>
              ) : (
                <ul className="divide-y divide-line">
                  {profiles.data.map((p) => (
                    <li key={p.id} className="flex items-center gap-3 py-1.5 text-[0.857rem]">
                      <span className="min-w-0 flex-1 truncate">{p.name}</span>
                      <span className="text-[0.714rem] text-subtle">{parseList(p.titles).length} Titel · {SCHEDULE[p.schedule]}{!p.enabled && " · aus"}</span>
                      <span className="w-36 text-right text-[0.714rem] text-subtle">{p.last_run_at ? fmtDateTime(p.last_run_at) : "nie gelaufen"}</span>
                      <Button size="sm" disabled={running || !p.enabled} onClick={() => void mutate(() => api.discoveryRun(p.id)).then(() => useMonitor.setState({ running: true }))}>
                        <Play className="size-3.5" />Starten
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>
        </Card>

        <Card>
          <CardHeader title="Benachrichtigungen" icon={<Mail className="size-4" />} subtitle="Neue Stellen mit hohem Score (Schwelle 70, in der App)"
            action={notifications.length ? <Button variant="ghost" size="sm" onClick={clearNotifications}>Leeren</Button> : null} />
          <div className="px-5 pb-5">
            {!notifications.length ? (
              <p className="text-[0.857rem] text-muted">Keine neuen Top-Treffer.</p>
            ) : (
              <ul className="space-y-1.5">
                {notifications.map((n) => (
                  <li key={`${n.id}-${n.at}`} className="flex items-center gap-2 text-[0.857rem]">
                    <span className="w-8 text-right font-semibold tabular-nums" style={{ color: scoreColor(n.score) }}>{Math.round(n.score)}</span>
                    <span className="min-w-0 flex-1 truncate">{n.title}{n.company && <span className="text-muted"> · {n.company}</span>}</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>

        <AiQueueCard />

        <Card>
          <CardHeader title="Quellenstatus" icon={<CircleCheck className="size-4" />} />
          <ul className="divide-y divide-line px-5 pb-4">
            {(sources.data ?? []).map((s) => (
              <li key={s.key} className="flex items-center gap-3 py-2 text-[0.857rem]">
                <span className="size-2 shrink-0 rounded-full" style={{ background: SRC_STATUS[s.last_status] ?? "var(--c-subtle)" }} />
                <span className="w-56 shrink-0 truncate">{s.name}</span>
                <span className="min-w-0 flex-1 truncate text-[0.786rem] text-muted" title={s.last_error}>
                  {s.access !== "automated" ? "nur Import/assistiert" : !s.enabled ? "deaktiviert" : s.last_run_at ? `${s.last_status}${s.last_error ? ` – ${s.last_error}` : ""}` : "noch nicht gelaufen"}
                </span>
                {s.last_run_at && <span className="text-[0.714rem] text-subtle">{fmtDateTime(s.last_run_at)}</span>}
              </li>
            ))}
          </ul>
        </Card>

        <Card>
          <CardHeader title="Laufhistorie" icon={<Clock className="size-4" />} />
          <div className="px-5 pb-5" data-testid="run-history">
            {!runs.data?.length ? (
              <EmptyState title="Noch keine Läufe" />
            ) : (
              <ul className="space-y-2">
                {runs.data.map((r) => (
                  <li key={r.id} className="rounded-lg border border-line p-2.5 text-[0.786rem]">
                    <div className="flex items-center gap-2">
                      {r.status === "error" ? <CircleX className="size-3.5 text-danger" /> : r.status === "partial" ? <TriangleAlert className="size-3.5 text-warning" /> : <CircleCheck className="size-3.5 text-success" />}
                      <span className="font-medium">{r.profile_name ?? (r.trigger === "import" ? "Import" : "–")}</span>
                      <Badge color={RUN_STATUS[r.status].color}>{RUN_STATUS[r.status].label}</Badge>
                      <Badge>{TRIGGER[r.trigger]}</Badge>
                      <span className="ml-auto text-subtle">{fmtDateTime(r.started_at)}</span>
                    </div>
                    <p className="mt-1 text-muted">{r.found} gefunden · {r.new_count} neu · {r.duplicates} Dubletten · {r.filtered} gefiltert</p>
                    {r.sources.length > 0 && (
                      <p className="mt-0.5 text-subtle">
                        {r.sources.map((s) => `${SOURCE_SHORT[s.source] ?? s.source}: ${s.status}${s.found ? ` (${s.found})` : ""}${s.error ? ` – ${s.error}` : ""}`).join(" · ")}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>
      </div>

      <h2 className="mt-8 mb-3 text-[1rem] font-semibold">Weitere Workflows</h2>
      <div className="grid gap-3 md:grid-cols-3">
        {["Bewerbungsunterlagen automatisch vorbereiten", "Nachfass-Erinnerungen", "Postfach-Auswertung"].map((t) => (
          <Card key={t} className="flex items-center gap-3 p-4 opacity-60" aria-disabled>
            <Workflow className="size-5 text-subtle" />
            <span className="flex-1 text-[0.857rem]">{t}</span>
            <Badge>Phase 5</Badge>
          </Card>
        ))}
      </div>
    </div>
  );
}
