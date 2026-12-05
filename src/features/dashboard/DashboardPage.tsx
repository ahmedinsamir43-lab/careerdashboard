import { Bot, CalendarClock, Gauge, ListTodo, PiggyBank, Send, Target, Timer, TrendingUp, Workflow, Sparkles, PartyPopper } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip as RTooltip, XAxis, YAxis } from "recharts";
import { api } from "@/lib/api";
import { computeKpis, weeklySubmissions } from "@/lib/domain/kpis";
import { STATUSES } from "@/lib/domain/status";
import { fmtNumber, fmtPercent, localDateTimeIso } from "@/lib/domain/format";
import { useData, usePolling } from "@/lib/useData";
import { useApp } from "@/store";
import { Topbar } from "@/components/layout";
import { Card, CardHeader, EmptyState, Spinner, cn, Button } from "@/components/ui";
import { AppointmentRow, TaskList } from "../applications/ApplicationDetail";

function Kpi({ label, value, sub, icon, accent = "var(--c-primary)", className }: { label: string; value: ReactNode; sub?: ReactNode; icon: ReactNode; accent?: string; className?: string }) {
  return (
    <Card className={cn("relative overflow-hidden p-5", className)}>
      <div className="pointer-events-none absolute -top-10 -right-10 size-32 rounded-full opacity-[0.14] blur-2xl" style={{ background: accent }} />
      <div className="flex items-center gap-2 text-[0.786rem] text-muted">
        <span className="grid size-7 place-items-center rounded-lg [&_svg]:size-4" style={{ background: `color-mix(in srgb, ${accent} 16%, transparent)`, color: accent }}>{icon}</span>
        {label}
      </div>
      <div className="mt-3 text-[2rem] leading-none font-semibold tracking-tight tabular-nums">{value}</div>
      {sub && <div className="mt-2 text-[0.75rem] text-subtle">{sub}</div>}
    </Card>
  );
}

function ChartTooltip({ active, payload, label, unit }: { active?: boolean; payload?: { value: number }[]; label?: string; unit: string }) {
  if (!active || !payload?.length) return null;
  return (
    <div className="rounded-lg border border-line-strong bg-elevated px-3 py-2 text-[0.786rem] shadow-xl">
      <div className="text-muted">{label}</div>
      <div className="font-semibold text-fg tabular-nums">{payload[0].value} {unit}</div>
    </div>
  );
}

export function DashboardPage() {
  const setNew = useApp((s) => s.setNewApplicationOpen);
  const openDetail = useApp((s) => s.openDetail);
  const navigate = useApp((s) => s.navigate);
  const { data, error } = useData(async () => {
    const [apps, history, tasks, appts] = await Promise.all([
      api.applicationOverview(true),
      api.list("status_history"),
      api.list("task", { done: false }),
      api.list("appointment"),
    ]);
    return { apps, history, tasks, appts };
  });
  const ollama = usePolling(() => api.ollamaStatus(), 30000);

  const kpis = useMemo(() => (data ? computeKpis(data.apps, data.history) : null), [data]);
  const weekly = useMemo(() => (data ? weeklySubmissions(data.apps, 12) : []), [data]);
  const appNames = useMemo(() => new Map(data?.apps.map((a) => [a.id, `${a.company_name}`]) ?? []), [data]);
  const upcoming = useMemo(() => {
    const now = localDateTimeIso(new Date());
    return (data?.appts ?? []).filter((a) => a.starts_at >= now).slice(0, 5);
  }, [data]);

  const hour = new Date().getHours();
  const greeting = hour < 11 ? "Guten Morgen" : hour < 18 ? "Guten Tag" : "Guten Abend";

  return (
    <div className="flex h-full flex-col">
      <Topbar title="Dashboard" subtitle={`${greeting} – hier ist der aktuelle Stand deiner Bewerbungen.`} />
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-6">
        {error && <p className="text-danger">{error}</p>}
        {!kpis && !error && <div className="grid h-40 place-items-center"><Spinner /></div>}
        {kpis && kpis.total === 0 && (
          <Card className="mb-6">
            <EmptyState icon={<Sparkles className="size-6" />} title="Willkommen bei CAREER OS"
              action={<div className="flex gap-2"><Button variant="primary" onClick={() => setNew(true)}>Erste Bewerbung anlegen</Button><Button onClick={() => navigate("profile")}>Profil ausfüllen</Button></div>}>
              Alle Kennzahlen werden ausschließlich aus deinen eigenen Daten berechnet. Sobald du Bewerbungen erfasst, erscheinen hier Funnel, Quoten und Rückmeldezeiten.
            </EmptyState>
          </Card>
        )}
        {kpis && data && (
          <div className="grid grid-cols-12 gap-4 animate-fade-in">
            {/* Bento-KPI-Grid */}
            <Kpi className="col-span-3" label="Bewerbungen" icon={<Send />} value={kpis.total}
              sub={`${kpis.submitted} versendet · ${kpis.drafts} Entwürfe`} />
            <Kpi className="col-span-3" label="Aktiv im Prozess" icon={<TrendingUp />} accent="#06B6D4" value={kpis.active}
              sub={`${kpis.awaitingResponse} warten auf Rückmeldung`} />
            <Kpi className="col-span-3" label="Einladungsquote" icon={<Target />} accent="#8B5CF6" value={fmtPercent(kpis.invitationRate)}
              sub={kpis.submitted ? `${kpis.reachedInterview} von ${kpis.submitted} bis Interview` : "Noch keine versendeten Bewerbungen"} />
            <Kpi className="col-span-3" label="Angebotsquote" icon={<PartyPopper />} accent="#22C55E" value={fmtPercent(kpis.offerRate)}
              sub={`${kpis.reachedOffer} Angebot(e) · ${kpis.accepted} Zusage(n)`} />

            <Card className="col-span-7 row-span-2">
              <CardHeader title="Bewerbungs-Funnel" icon={<Gauge className="size-4" />} subtitle="Anzahl versendeter Bewerbungen, die die jeweilige Stufe mindestens erreicht haben (aus Statushistorie)" />
              <div className="space-y-2.5 px-5 pt-2 pb-5">
                {kpis.funnel.map((f) => {
                  const max = Math.max(1, kpis.funnel[0].count);
                  return (
                    <div key={f.status} className="grid grid-cols-[110px_1fr_72px] items-center gap-3 text-[0.857rem]" title={`${f.label}: ${f.count} (${fmtPercent(f.rate)})`}>
                      <span className="text-muted">{f.label}</span>
                      <div className="h-6 overflow-hidden rounded-md bg-hover">
                        <div className="h-full rounded-r-[4px] bg-primary transition-[width] duration-500" style={{ width: `${(f.count / max) * 100}%`, opacity: 0.45 + 0.55 * (f.count / max) }} />
                      </div>
                      <span className="text-right tabular-nums"><b>{f.count}</b> <span className="text-subtle">{f.rate != null ? fmtPercent(f.rate) : ""}</span></span>
                    </div>
                  );
                })}
              </div>
            </Card>

            <Kpi className="col-span-5" label="Ø Rückmeldezeit" icon={<Timer />} accent="#F59E0B"
              value={kpis.avgResponseDays != null ? `${fmtNumber(kpis.avgResponseDays)} Tage` : "–"}
              sub={kpis.responsesMeasured ? `Gemessen an ${kpis.responsesMeasured} Rückmeldung(en): Versand → erster Statuswechsel` : "Wird gemessen, sobald Unternehmen reagieren"} />
            <Kpi className="col-span-5" label="Ø Profil-Matching" icon={<Sparkles />} accent="var(--c-ai)"
              value={kpis.avgMatchScore != null ? `${Math.round(kpis.avgMatchScore)} %` : "–"}
              sub={kpis.matchScored ? `${kpis.matchScored} Bewerbung(en) bewertet` : "Matching-Engine folgt in Phase 3 – keine Werte erfunden"} />

            <Card className="col-span-7">
              <CardHeader title="Versendete Bewerbungen pro Woche" icon={<Send className="size-4" />} subtitle="Letzte 12 Wochen, nach Bewerbungsdatum" />
              <div className="h-48 px-2 pb-3">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart data={weekly} margin={{ top: 8, right: 16, left: -16, bottom: 0 }}>
                    <CartesianGrid vertical={false} stroke="var(--c-border)" />
                    <XAxis dataKey="label" tickLine={false} axisLine={false} tick={{ fill: "var(--c-subtle)", fontSize: 11 }} interval={1} />
                    <YAxis allowDecimals={false} tickLine={false} axisLine={false} tick={{ fill: "var(--c-subtle)", fontSize: 11 }} width={40} />
                    <RTooltip cursor={{ fill: "var(--c-hover)" }} content={<ChartTooltip unit="Bewerbung(en)" />} />
                    <Bar dataKey="count" fill="var(--c-primary)" radius={[4, 4, 0, 0]} maxBarSize={28} />
                  </BarChart>
                </ResponsiveContainer>
              </div>
            </Card>

            <Card className="col-span-5">
              <CardHeader title="Statusverteilung" subtitle="Alle Bewerbungen inkl. Archiv" />
              <div className="px-5 pb-5">
                <div className="mb-3 flex h-2.5 gap-[2px] overflow-hidden rounded-full bg-hover">
                  {STATUSES.filter((s) => kpis.statusCounts[s.id] > 0).map((s) => (
                    <div key={s.id} style={{ flexGrow: kpis.statusCounts[s.id], background: s.color }} title={`${s.label}: ${kpis.statusCounts[s.id]}`} />
                  ))}
                </div>
                <div className="grid grid-cols-3 gap-x-3 gap-y-1.5">
                  {STATUSES.map((s) => (
                    <div key={s.id} className="flex items-center gap-1.5 text-[0.786rem]">
                      <span className="size-2 rounded-full" style={{ background: s.color }} />
                      <span className="flex-1 truncate text-muted">{s.label}</span>
                      <span className="tabular-nums">{kpis.statusCounts[s.id]}</span>
                    </div>
                  ))}
                </div>
              </div>
            </Card>

            <Card className="col-span-4">
              <CardHeader title="Nächste Termine" icon={<CalendarClock className="size-4" />} />
              <div className="divide-y divide-line px-5 pb-3">
                {upcoming.length === 0 && <p className="pb-3 text-[0.857rem] text-muted">Keine anstehenden Termine.</p>}
                {upcoming.map((a) => (
                  <button key={a.id} type="button" className="block w-full text-left" onClick={() => a.application_id && openDetail(a.application_id)}>
                    <AppointmentRow a={a} sub={a.application_id ? appNames.get(a.application_id) : null} />
                  </button>
                ))}
              </div>
            </Card>

            <Card className="col-span-4">
              <CardHeader title="Offene Aufgaben" icon={<ListTodo className="size-4" />} subtitle={`${data.tasks.length} offen`} />
              <div className="max-h-72 overflow-y-auto px-5 pb-3">
                {data.tasks.length === 0 ? <p className="pb-3 text-[0.857rem] text-muted">Alles erledigt.</p> :
                  <TaskList tasks={data.tasks.slice(0, 8)} showApp={(t) => (t.application_id ? appNames.get(t.application_id) ?? null : null)} />}
              </div>
            </Card>

            <Card className="col-span-4">
              <CardHeader title="Automatisierung & KI" icon={<Bot className="size-4" />} subtitle="Nur gemessene Werte" />
              <dl className="space-y-3 px-5 pb-5 text-[0.857rem]">
                <Row icon={<Bot />} label="Lokale KI (Ollama)" value={ollama == null ? "…" : ollama.reachable ? `verbunden · ${ollama.models.length} Modell(e)` : "nicht verbunden"} />
                <Row icon={<PiggyBank />} label="KI-Kosten diesen Monat" value="0,00 € von 0,00 € Budget" hint="Cloud-KI ist deaktiviert; es fallen keine API-Kosten an." />
                <Row icon={<Workflow />} label="Workflows" value="Workflow-Engine ab Phase 5" muted />
                <Row icon={<Timer />} label="Zeitersparnis" value="Messung ab Phase 7" muted hint="Wird aus manuell erfassten Referenzzeiten vs. gemessenen Bearbeitungszeiten berechnet." />
              </dl>
            </Card>
          </div>
        )}
      </div>
    </div>
  );
}

function Row({ icon, label, value, muted, hint }: { icon: ReactNode; label: string; value: string; muted?: boolean; hint?: string }) {
  return (
    <div className="flex items-start gap-2.5" title={hint}>
      <span className="mt-0.5 text-subtle [&_svg]:size-4">{icon}</span>
      <div className="min-w-0 flex-1">
        <dt className="text-[0.75rem] text-subtle">{label}</dt>
        <dd className={cn("truncate", muted && "text-subtle")}>{value}</dd>
      </div>
    </div>
  );
}
