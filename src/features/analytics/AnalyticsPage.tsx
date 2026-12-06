import { useMemo, useState } from "react";
import { ChartColumn, FlaskConical } from "lucide-react";
import { api } from "@/lib/api";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Topbar } from "@/components/layout";
import { Badge, Input, Select, Spinner, Tabs } from "@/components/ui";
import { t } from "@/lib/i18n";
import { todayIso } from "@/lib/domain/format";
import { Overview } from "./Overview";
import { Impact } from "./Impact";
import { Costs } from "./Costs";
import { AiReport } from "./AiReport";

type Tab = "overview" | "impact" | "costs";
type Preset = "all" | "30" | "90" | "year" | "custom";

function shift(days: number) {
  const d = new Date();
  d.setDate(d.getDate() - days);
  return todayIso(d);
}

/** Analytics & Business Impact (B1–B3) sowie Kosten/Ressourcen (K2, K4). */
export function AnalyticsPage() {
  const demo = useApp((s) => s.demo);
  const [tab, setTab] = useState<Tab>("overview");
  const [preset, setPreset] = useState<Preset>("all");
  const [custom, setCustom] = useState({ from: shift(30), to: todayIso(new Date()) });
  const range = useMemo(() => {
    switch (preset) {
      case "30": return { from: shift(29), to: null };
      case "90": return { from: shift(89), to: null };
      case "year": return { from: `${new Date().getFullYear()}-01-01`, to: null };
      case "custom": return { from: custom.from || null, to: custom.to || null };
      default: return { from: null, to: null };
    }
  }, [preset, custom]);
  const data = useData(async () => {
    if (tab === "impact") return { impact: await api.analyticsImpact(range.from, range.to) };
    if (tab === "costs") return { costs: await api.analyticsCosts(range.from, range.to) };
    return { report: await api.analyticsReport(range.from, range.to) };
  }, [tab, range.from, range.to]);
  const d = data.data;

  return (
    <div className="flex h-full flex-col">
      <Topbar title="Analytics" subtitle={t("Kennzahlen, Business Impact und Kosten – berechnet aus deinen lokalen Daten")}
        actions={demo ? <Badge color="var(--c-ai)"><FlaskConical className="size-3" />{t("Demo-Daten")}</Badge> : undefined} />
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-6">
        <div className="mb-5 flex flex-wrap items-center gap-3">
          <Tabs value={tab} onChange={setTab} items={[
            { id: "overview", label: <><ChartColumn className="size-4" />{t("Übersicht")}</> },
            { id: "impact", label: t("Business Impact") },
            { id: "costs", label: t("Kosten & Ressourcen") },
          ]} />
          <div className="ml-auto flex flex-wrap items-center gap-2">
            <Select aria-label={t("Zeitraum")} data-testid="an-period" className="w-44" value={preset} onChange={(e) => setPreset(e.target.value as Preset)}>
              <option value="all">{t("Gesamter Zeitraum")}</option>
              <option value="30">{t("Letzte 30 Tage")}</option>
              <option value="90">{t("Letzte 90 Tage")}</option>
              <option value="year">{t("Dieses Jahr")}</option>
              <option value="custom">{t("Eigener Zeitraum")}</option>
            </Select>
            {preset === "custom" && (
              <>
                <Input type="date" aria-label={t("Von")} className="w-40" value={custom.from} onChange={(e) => setCustom({ ...custom, from: e.target.value })} />
                <Input type="date" aria-label={t("Bis")} className="w-40" value={custom.to} onChange={(e) => setCustom({ ...custom, to: e.target.value })} />
              </>
            )}
          </div>
        </div>
        {data.error && <p className="text-danger">{data.error}</p>}
        {!(tab === "overview" ? d?.report : tab === "impact" ? d?.impact : d?.costs) && !data.error && <div className="grid h-40 place-items-center"><Spinner /></div>}
        {d?.report && tab === "overview" && <Overview r={d.report} range={range} onRange={(r) => {
          if (!r.from && !r.to) setPreset("all");
          else { setCustom({ from: r.from ?? "", to: r.to ?? "" }); setPreset("custom"); }
        }} />}
        {d?.report && tab === "overview" && d.report.applications.total > 0 && <div className="mt-4 grid grid-cols-12"><AiReport from={range.from} to={range.to} /></div>}
        {d?.impact && tab === "impact" && <Impact r={d.impact} />}
        {d?.costs && tab === "costs" && <Costs c={d.costs} />}
        <p className="mt-6 text-[0.714rem] text-subtle">
          {t("Kennzeichnung: „gemessen“ = aus gespeicherten Daten berechnet, „manuell“ = von dir eingetragen, „berechnet“ = aus beidem abgeleitet, „simuliert“ = Demo-Daten. Es werden keine Werte geschätzt oder ergänzt.")}
        </p>
      </div>
    </div>
  );
}
