import { Cpu, Database, Lock, PiggyBank, Receipt } from "lucide-react";
import { Bar as RBar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip as RTooltip, XAxis, YAxis } from "recharts";
import type { AnCosts } from "@/lib/types";
import { api } from "@/lib/api";
import { usePolling } from "@/lib/useData";
import { AGENT_LABEL, useAi } from "@/features/ai/store";
import { Badge, Card, CardHeader } from "@/components/ui";
import { fmtBytes } from "@/lib/domain/format";
import { t } from "@/lib/i18n";
import { OriginBadge, Stat, Table, eur, ms, num } from "./shared";

/** K4 + K2: Anfragen, Tokens, Laufzeiten, Kosten, Budget; aktuelle Ressourcen. */
export function Costs({ c }: { c: AnCosts }) {
  const tot = c.total;
  const ai = useAi((s) => s.status);
  const sys = usePolling(() => api.systemStats(), 5000);
  const rows = (list: typeof c.by_agent, agents = false) =>
    list.map((r) => [agents ? (AGENT_LABEL[r.key] ?? r.key) : r.key, r.requests, r.cached, r.errors, num(r.tokens_in, 0), num(r.tokens_out, 0), ms(r.avg_ms), eur(r.cost_eur)]);
  const head = [t("Bezeichnung"), t("Anfragen"), t("Cache"), t("Fehler"), t("Tokens ein"), t("Tokens aus"), t("Ø Laufzeit"), t("Kosten")];
  return (
    <div className="grid grid-cols-12 gap-4" data-testid="an-costs">
      <Stat className="col-span-6 xl:col-span-3" testid="cost-budget" label={t("API-Budget pro Monat")} value={eur(c.budget.limit_eur)} sub={t("Cloud-KI gesperrt (Budget 0 €)")} origin="manual" />
      <Stat className="col-span-6 xl:col-span-3" testid="cost-spent" label={t("Ausgegeben diesen Monat")} value={eur(c.budget.spent_month_eur)} sub={t("Rest: {r}", { r: eur(c.budget.remaining_eur) })} origin="measured" />
      <Stat className="col-span-6 xl:col-span-3" label={t("KI-Anfragen")} value={tot?.requests ?? 0} sub={t("{d} erledigt · {c} aus Cache · {e} Fehler", { d: tot?.done ?? 0, c: tot?.cached ?? 0, e: tot?.errors ?? 0 })} origin="measured" />
      <Stat className="col-span-6 xl:col-span-3" label={t("Tokens (ein / aus)")} value={`${num(tot?.tokens_in ?? 0, 0)} / ${num(tot?.tokens_out ?? 0, 0)}`} sub={t("Rechenzeit gesamt {d}", { d: ms(tot?.duration_ms ?? 0) })} origin="measured" />

      <Card className="col-span-12 xl:col-span-7">
        <CardHeader icon={<Receipt className="size-4" />} title={t("KI-Anfragen pro Monat")} subtitle={t("Abgeschlossene Aufträge der lokalen Warteschlange")} action={<OriginBadge origin="measured" />} />
        <div className="h-52 px-2 pb-3">
          {c.by_month.length ? (
            <ResponsiveContainer width="100%" height="100%">
              <BarChart data={c.by_month} margin={{ top: 8, right: 16, left: -16, bottom: 0 }}>
                <CartesianGrid vertical={false} stroke="var(--c-border)" />
                <XAxis dataKey="key" tickLine={false} axisLine={false} tick={{ fill: "var(--c-subtle)", fontSize: 11 }} />
                <YAxis allowDecimals={false} tickLine={false} axisLine={false} tick={{ fill: "var(--c-subtle)", fontSize: 11 }} width={40} />
                <RTooltip cursor={{ fill: "var(--c-hover)" }} contentStyle={{ background: "var(--c-elevated)", border: "1px solid var(--c-border-strong)", borderRadius: 8, fontSize: 12 }} />
                <RBar dataKey="requests" name={t("Anfragen")} fill="var(--c-ai)" radius={[4, 4, 0, 0]} maxBarSize={28} />
              </BarChart>
            </ResponsiveContainer>
          ) : <p className="px-3 pt-4 text-[0.857rem] text-muted">{t("Noch keine KI-Aufträge im Zeitraum.")}</p>}
        </div>
      </Card>

      <Card className="col-span-12 xl:col-span-5">
        <CardHeader icon={<PiggyBank className="size-4" />} title={t("Anbieter & Budget")} />
        <div className="space-y-2 px-5 pb-5 text-[0.786rem]">
          <p className="text-muted">{t(c.budget.note)}</p>
          {(ai?.providers ?? []).map((p) => (
            <div key={p.key} className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5">{!p.enabled && <Lock className="size-3.5 text-subtle" />}{p.name}</span>
              <Badge color={p.enabled ? "var(--c-success)" : undefined}>{p.enabled ? t("aktiv · {c}", { c: p.cost }) : t("gesperrt")}</Badge>
            </div>
          ))}
        </div>
      </Card>

      <Card className="col-span-12 xl:col-span-6">
        <CardHeader title={t("Nach Agent")} />
        <Table testid="cost-agents" empty={t("Noch keine KI-Aufträge im Zeitraum.")} head={head} rows={rows(c.by_agent, true)} />
      </Card>
      <Card className="col-span-12 xl:col-span-6">
        <CardHeader title={t("Nach Modell")} />
        <Table empty={t("Noch keine KI-Aufträge im Zeitraum.")} head={head} rows={rows(c.by_model)} />
      </Card>

      <Card className="col-span-12">
        <CardHeader icon={<Cpu className="size-4" />} title={t("Ressourcen (aktuell)")} subtitle={t("Live-Werte des Systemmonitors, alle 5 s bei sichtbarem Fenster")} action={<OriginBadge origin="measured" />} />
        <div className="grid grid-cols-2 gap-4 px-5 pb-5 text-[0.786rem] md:grid-cols-4" data-testid="cost-resources">
          <div><div className="text-subtle">{t("RAM belegt")}</div><div className="text-[1rem] tabular-nums">{api.kind === "preview" ? "–" : `${fmtBytes(sys?.used_memory)} / ${fmtBytes(sys?.total_memory)}`}</div></div>
          <div><div className="text-subtle">{t("App-Speicher")}</div><div className="text-[1rem] tabular-nums">{fmtBytes(sys?.app_memory)}</div></div>
          <div><div className="flex items-center gap-1 text-subtle"><Database className="size-3.5" />{t("Datenbank")}</div><div className="text-[1rem] tabular-nums">{fmtBytes(sys?.db_size)}</div></div>
          <div>
            <div className="text-subtle">{t("KI-Warteschlange")}</div>
            <div className="text-[1rem] tabular-nums">{ai ? t("{q} wartend · {r} aktiv", { q: ai.queue.queued, r: ai.queue.running }) : "–"}</div>
            <div className="text-[0.714rem] text-subtle">{ai?.model ? t("Modell {m} · Modus {o}", { m: ai.model, o: ai.mode }) : t("Kein Modell verbunden")}</div>
          </div>
        </div>
      </Card>
    </div>
  );
}
