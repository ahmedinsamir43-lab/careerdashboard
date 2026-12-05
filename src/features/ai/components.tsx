/** Gemeinsame KI-Bausteine: Statusanzeigen, Einstellungen, Warteschlange, Matching-Gewichte. */
import { Bot, Brain, Pause, Play, RotateCcw, Scale, ShieldCheck, Square, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { AiJob, AiJobStatus, MatchWeight } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, EmptyState, Input, LabeledSwitch, Select, Spinner, cn } from "@/components/ui";
import { AGENT_LABEL, fmtDuration, useAi } from "./store";

export const JOB_STATUS: Record<AiJobStatus, { label: string; color: string }> = {
  queued: { label: "wartet", color: "var(--c-subtle)" },
  running: { label: "läuft", color: "var(--c-ai)" },
  done: { label: "fertig", color: "var(--c-success)" },
  error: { label: "Fehler", color: "var(--c-danger)" },
  cancelled: { label: "abgebrochen", color: "var(--c-subtle)" },
};

export function JobStatusBadge({ status }: { status: AiJobStatus }) {
  const s = JOB_STATUS[status];
  return <Badge color={s.color}>{status === "running" && <Spinner className="size-3 text-ai" />}{s.label}</Badge>;
}

/** Messwerte eines Auftrags (aus Ollama gemessen). */
export function JobMeta({ job }: { job: Pick<AiJob, "model" | "tokens_in" | "tokens_out" | "duration_ms" | "cached" | "cost_eur"> }) {
  return (
    <span className="text-[0.75rem] text-subtle">
      {job.model}
      {job.cached ? " · aus Cache" : job.tokens_out != null ? ` · ${job.tokens_in ?? 0} → ${job.tokens_out} Token · ${fmtDuration(job.duration_ms)}` : ""}
      {" · "}
      {job.cost_eur.toFixed(2).replace(".", ",")} €
    </span>
  );
}

/** Hinweis, wenn KI nicht nutzbar ist – Kernfunktionen bleiben verfügbar. */
export function AiAvailability({ compact }: { compact?: boolean }) {
  const st = useAi((s) => s.status);
  if (!st) return null;
  if (st.reachable && st.model) return null;
  const msg = !st.reachable
    ? "Lokale KI (Ollama) ist nicht erreichbar. Die regelbasierten Funktionen arbeiten ohne KI."
    : `Kein Ollama-Modell installiert. Empfohlen für 8 GB RAM: ollama pull ${st.default_model}`;
  return <p className={cn("rounded-lg bg-hover px-3 py-2 text-[0.786rem] text-muted", compact && "py-1.5")}>{msg}</p>;
}

/** Live-Ausgabe eines laufenden Auftrags (gestreamt). */
export function StreamTail({ id }: { id: number }) {
  const tk = useAi((s) => s.tokens[id]);
  const ev = useAi((s) => s.events[id]);
  if (!tk && !ev) return null;
  return (
    <div className="mt-1.5 rounded-lg bg-bg/40 p-2 font-mono text-[0.714rem] text-muted">
      {ev?.message && <div className="mb-0.5 text-subtle">{ev.message}</div>}
      {tk && <div className="line-clamp-3 break-all">{tk.chars} Zeichen · …{tk.tail.slice(-160)}</div>}
    </div>
  );
}

// ----------------------------------------------------------------------------- Einstellungen

export function AiSettingsCard() {
  const st = useAi((s) => s.status);
  const refresh = useAi((s) => s.refresh);
  useEffect(() => void refresh(), [refresh]);
  const configure = async (o: { mode?: string; model?: string }) => {
    await mutate(() => api.aiConfigure(o), "KI-Einstellung gespeichert");
    await refresh();
  };
  return (
    <Card className="col-span-2">
      <CardHeader title="Lokale KI" icon={<Brain className="size-4" />}
        subtitle={st ? (st.reachable ? `Ollama ${st.version ?? ""} verbunden · ${st.free_memory_mb} MB RAM frei (gemessen)` : "Ollama nicht erreichbar – KI ist optional") : "…"}
        action={<Button size="sm" variant="ghost" onClick={() => void refresh()}>Neu prüfen</Button>} />
      {!st ? <div className="px-5 pb-5"><Spinner /></div> : (
        <div className="grid gap-5 px-5 pb-5 lg:grid-cols-2">
          <div className="space-y-4">
            <div>
              <label htmlFor="ai-model" className="mb-1.5 block text-[0.786rem] text-muted">Modell</label>
              <Select id="ai-model" value={st.configured_model && st.models.some((m) => m.name === st.configured_model) ? st.configured_model : ""} disabled={!st.models.length}
                onChange={(e) => void configure({ model: e.target.value })}>
                <option value="">Automatisch ({st.model ?? `empfohlen: ${st.default_model}`})</option>
                {st.models.map((m) => <option key={m.name} value={m.name}>{m.name} · {(m.size / 1e9).toFixed(1).replace(".", ",")} GB</option>)}
              </Select>
              <p className="mt-1 text-[0.75rem] text-subtle">
                Für 8 GB RAM empfohlen: <code>{st.default_model}</code> (DE/EN). Modelle werden nicht automatisch heruntergeladen.
              </p>
            </div>
            <div>
              <p className="mb-1.5 text-[0.786rem] text-muted">Leistungsmodus</p>
              <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Leistungsmodus">
                {st.modes.map((m) => (
                  <button key={m.key} type="button" role="radio" aria-checked={st.mode === m.key} onClick={() => void configure({ mode: m.key })}
                    className={cn("rounded-xl border px-3 py-2 text-left", st.mode === m.key ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>
                    <span className="block text-[0.857rem] font-medium">{m.label}</span>
                    <span className="block text-[0.714rem] text-subtle">Kontext {m.num_ctx} · {m.num_thread ?? "alle"} Threads · ≥ {m.min_free_mb} MB frei</span>
                  </button>
                ))}
              </div>
              <p className="mt-1.5 text-[0.75rem] text-subtle">{st.modes.find((m) => m.key === st.mode)?.description} Inferenz läuft immer sequenziell (ein Auftrag zur Zeit).</p>
            </div>
            <LabeledSwitch checked={st.paused} label="KI-Warteschlange pausieren" onChange={(v) => void mutate(() => api.aiPause(v), v ? "Warteschlange pausiert" : "Warteschlange fortgesetzt").then(refresh)} />
          </div>
          <div className="space-y-3 text-[0.857rem]">
            <div className="flex justify-between"><span className="text-muted">Monatliches API-Budget</span><b>{st.budget.limit_eur.toFixed(2).replace(".", ",")} €</b></div>
            <div className="flex justify-between"><span className="text-muted">Bisherige KI-Kosten (gemessen)</span><b>{st.queue.cost_eur.toFixed(2).replace(".", ",")} €</b></div>
            <div className="flex justify-between"><span className="text-muted">Token gesamt (ein / aus)</span><b>{st.queue.tokens_in.toLocaleString("de-DE")} / {st.queue.tokens_out.toLocaleString("de-DE")}</b></div>
            <ul className="divide-y divide-line rounded-lg border border-line">
              {st.providers.map((p) => (
                <li key={p.key} className={cn("flex items-center justify-between px-3 py-2", !p.enabled && "opacity-60")}>
                  <span>{p.name}</span>
                  <span className="text-[0.786rem] text-muted">{p.enabled ? `aktiv · ${p.cost}` : p.reason}</span>
                </li>
              ))}
            </ul>
            <p className="flex gap-2 rounded-lg bg-success/10 px-3 py-2 text-[0.786rem] text-success">
              <ShieldCheck className="size-4 shrink-0" /> Externe Inhalte (Anzeigen, Lebensläufe) werden als Daten markiert und nicht als Anweisungen ausgeführt. KI-Antworten werden gegen ein Schema geprüft; unbelegte Angaben werden entfernt oder markiert.
            </p>
          </div>
        </div>
      )}
    </Card>
  );
}

export function WeightsCard() {
  const { data } = useData(() => api.matchWeights(), []);
  const [w, setW] = useState<MatchWeight[] | null>(null);
  useEffect(() => setW(data ?? null), [data]);
  const sum = (w ?? []).reduce((a, x) => a + (Number.isFinite(x.weight) ? x.weight : 0), 0);
  const dirty = JSON.stringify(w) !== JSON.stringify(data);
  const save = async () => {
    if (!w) return;
    await mutate(() => api.matchWeightsSet(Object.fromEntries(w.map((x) => [x.key, x.weight]))), "Gewichte gespeichert");
  };
  return (
    <Card className="col-span-2">
      <CardHeader title="Matching-Gewichte" icon={<Scale className="size-4" />}
        subtitle="Gewichtung der Kategorien im regelbasierten Profil-Matching. Kategorien ohne Anforderungen in einer Anzeige werden nicht mitgezählt."
        action={<Button size="sm" variant="ghost" onClick={() => void mutate(() => api.matchWeightsSet(null), "Standardgewichte wiederhergestellt")}><RotateCcw className="size-3.5" />Standard</Button>} />
      {!w ? <div className="px-5 pb-5"><Spinner /></div> : (
        <div className="px-5 pb-5">
          <div className="grid grid-cols-3 gap-3 lg:grid-cols-6">
            {w.map((x, i) => (
              <div key={x.key}>
                <label htmlFor={`w-${x.key}`} className="mb-1 block text-[0.786rem] text-muted">{x.label}</label>
                <Input id={`w-${x.key}`} type="number" min={0} max={100} step={1} value={Number.isFinite(x.weight) ? x.weight : ""}
                  onChange={(e) => setW(w.map((y, j) => (j === i ? { ...y, weight: e.target.valueAsNumber } : y)))} />
                <p className="mt-0.5 text-[0.714rem] text-subtle">{sum > 0 && Number.isFinite(x.weight) ? `${Math.round((x.weight / sum) * 100)} %` : "–"}</p>
              </div>
            ))}
          </div>
          <div className="mt-3 flex items-center justify-between">
            <p className="text-[0.75rem] text-subtle">Summe {sum} – wird automatisch auf 100 % normiert. Das Ergebnis ist eine Profil-Passung, kein „ATS-Score“.</p>
            <Button variant="primary" size="sm" disabled={!dirty || sum <= 0 || w.some((x) => !Number.isFinite(x.weight) || x.weight < 0 || x.weight > 100)} onClick={() => void save()}>Speichern</Button>
          </div>
        </div>
      )}
    </Card>
  );
}

// ----------------------------------------------------------------------------- Warteschlange

export function AiQueueCard() {
  const st = useAi((s) => s.status);
  const waiting = useAi((s) => s.waiting);
  const refresh = useAi((s) => s.refresh);
  const version = useAi((s) => s.version);
  const jobs = useData(() => api.aiJobs({ limit: 40 }), [version]);
  const navigate = useApp((s) => s.navigate);
  const act = async (fn: () => Promise<unknown>, msg?: string) => {
    await mutate(fn, msg);
    await refresh();
  };
  return (
    <Card>
      <CardHeader title="KI-Warteschlange" icon={<Bot className="size-4" />}
        subtitle={st ? `${st.model ?? "kein Modell"} · ${st.modes.find((m) => m.key === st.mode)?.label ?? st.mode} · ${st.queue.queued} wartend` : undefined}
        action={
          <div className="flex gap-1.5">
            {st && (st.paused
              ? <Button size="sm" onClick={() => void act(() => api.aiPause(false), "Fortgesetzt")}><Play className="size-3.5" />Fortsetzen</Button>
              : <Button size="sm" variant="ghost" onClick={() => void act(() => api.aiPause(true), "Pausiert")}><Pause className="size-3.5" />Pausieren</Button>)}
            <Button size="sm" variant="ghost" aria-label="Abgeschlossene Aufträge entfernen" onClick={() => void act(() => api.aiClear(), "Verlauf geleert")}><Trash2 className="size-3.5" /></Button>
          </div>
        } />
      <div className="space-y-2 px-5 pb-5" data-testid="ai-queue">
        <AiAvailability compact />
        {st?.paused && <p className="rounded-lg bg-warning/10 px-3 py-1.5 text-[0.786rem] text-warning">Pausiert – neue Aufträge werden eingereiht, aber nicht ausgeführt.</p>}
        {waiting && <p className="rounded-lg bg-warning/10 px-3 py-1.5 text-[0.786rem] text-warning">{waiting}</p>}
        {jobs.loading && !jobs.data ? <Spinner /> : !jobs.data?.length ? (
          <EmptyState title="Keine KI-Aufträge">Aufträge entstehen über Matching, Dokument-Assistent oder Lebenslauf-Import. <button type="button" className="text-primary hover:underline" onClick={() => navigate("settings")}>KI-Einstellungen</button></EmptyState>
        ) : (
          <ul className="max-h-[420px] divide-y divide-line overflow-y-auto">
            {jobs.data.map((j) => (
              <li key={j.id} className="py-2">
                <div className="flex items-center gap-2">
                  <JobStatusBadge status={j.status} />
                  <span className="min-w-0 flex-1 truncate text-[0.857rem]">{AGENT_LABEL[j.agent] ?? j.agent}{j.ref_type && j.ref_id ? <span className="text-subtle"> · {REF[j.ref_type] ?? j.ref_type} #{j.ref_id}</span> : null}</span>
                  {j.priority === 1 && <Badge>hoch</Badge>}
                  {(j.status === "queued" || j.status === "running") && <Button size="sm" variant="ghost" aria-label="Abbrechen" onClick={() => void act(() => api.aiCancel(j.id), "Abbruch angefordert")}><Square className="size-3.5" /></Button>}
                  {(j.status === "error" || j.status === "cancelled") && <Button size="sm" variant="ghost" aria-label="Wiederholen" onClick={() => void act(() => api.aiRetry(j.id), "Erneut eingereiht")}><RotateCcw className="size-3.5" /></Button>}
                </div>
                <div className="mt-0.5 flex flex-wrap gap-x-2"><JobMeta job={j} /><span className="text-[0.75rem] text-subtle">· {fmtDateTime(j.created_at)}</span></div>
                {j.error && <p className="mt-0.5 text-[0.75rem] text-danger">{j.error}</p>}
                {j.status === "running" && <StreamTail id={j.id} />}
              </li>
            ))}
          </ul>
        )}
      </div>
    </Card>
  );
}

const REF: Record<string, string> = { application: "Bewerbung", document: "Dokument", profile: "Profil", job: "Stelle" };
