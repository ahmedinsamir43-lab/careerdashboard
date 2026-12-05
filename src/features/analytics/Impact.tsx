import { useEffect, useState } from "react";
import { Clock, Coins, Gauge, Save, Timer, Trash2 } from "lucide-react";
import type { ImpactReport, ImpactSettings } from "@/lib/types";
import { api } from "@/lib/api";
import { mutate, useApp } from "@/store";
import { Button, Card, CardHeader, Input, LabeledSwitch } from "@/components/ui";
import { t } from "@/lib/i18n";
import { OriginBadge, Stat, Table, eur, minutes, num, pct } from "./shared";

/** B2: Referenzzeiten (manuell) vs. gemessene aktive Zeit, Ersparnis, Automatisierungsgrad, Nutzen, Kosten. */
export function Impact({ r }: { r: ImpactReport }) {
  const demo = useApp((s) => s.demo);
  const [s, setS] = useState<ImpactSettings>(r.settings);
  useEffect(() => setS(r.settings), [r.settings]);
  const dirty = JSON.stringify(s) !== JSON.stringify(r.settings);
  const setRef = (k: string, v: string) => {
    const n = v.trim() === "" ? NaN : Number(v.replace(",", "."));
    const next = { ...s.reference_min };
    if (Number.isFinite(n) && n > 0) next[k] = n;
    else delete next[k];
    setS({ ...s, reference_min: next });
  };
  const tot = r.totals;
  return (
    <div className="grid grid-cols-12 gap-4" data-testid="an-impact">
      <Card className="col-span-12 p-4 text-[0.786rem] text-muted">
        {t("Gemessen wird die aktive Zeit in CAREER OS je Bereich (sichtbares Fenster, Eingabe in der letzten Minute). Die Referenzzeit je Einheit – wie lange die Tätigkeit ohne CAREER OS dauert – trägst du selbst ein. Ohne Referenzzeit wird keine Ersparnis ausgewiesen.")}
        {demo && <span className="ml-1 text-ai">{t("Demo-Modus: Zeiten und Referenzwerte sind simuliert.")}</span>}
      </Card>

      <Stat className="col-span-6 xl:col-span-3" testid="impact-saved" label={t("Zeitersparnis")} value={minutes(tot.saved_min)}
        sub={tot.compared ? t("{n} von 5 Tätigkeiten verglichen · {p}", { n: tot.compared, p: pct(tot.saved_pct) }) : t("Referenzzeiten eintragen, um zu vergleichen")} origin="derived" />
      <Stat className="col-span-6 xl:col-span-3" label={t("Automatisierungsgrad")} value={pct(r.automation_rate)} sub={t("Anteil automatisch erzeugter Einträge")} origin="measured" />
      <Stat className="col-span-6 xl:col-span-3" testid="impact-value" label={t("Nutzen (Ersparnis × Stundensatz)")} value={eur(r.value_eur)}
        sub={s.hourly_rate > 0 ? t("Stundensatz {r}", { r: eur(r.settings.hourly_rate) }) : t("Stundensatz nicht gesetzt")} origin="derived" />
      <Stat className="col-span-6 xl:col-span-3" testid="impact-cost" label={t("Kosten je Bewerbung")} value={eur(r.costs.per_application_eur)}
        sub={t("{a} API (gemessen) + {o} sonstige (manuell) · {n} versendet", { a: eur(r.costs.api_eur), o: eur(r.costs.other_eur), n: r.costs.submitted })} origin="derived" />

      <Card className="col-span-12">
        <CardHeader icon={<Timer className="size-4" />} title={t("Tätigkeiten")} subtitle={t("Einheiten und aktive Zeit im gewählten Zeitraum")} />
        <Table testid="impact-table" empty="" head={[t("Tätigkeit"), t("Einheiten"), t("Gemessen gesamt"), t("Je Einheit"), t("Referenz je Einheit"), t("Referenz gesamt"), t("Ersparnis")]}
          rows={r.activities.map((a) => [
            <div key="l"><div>{t(a.label)}</div><div className="text-[0.714rem] text-subtle">{t("Einheit: {u}", { u: t(a.unit) })}</div></div>,
            a.units,
            <span key="m" className="inline-flex items-center gap-1">{minutes(a.measured_min)} <OriginBadge origin="measured" /></span>,
            minutes(a.per_unit_min),
            <Input key={`i-${a.key}-${r.settings.reference_min[a.key] ?? ""}`} aria-label={t("Referenzzeit {a} in Minuten", { a: t(a.label) })} data-testid={`impact-ref-${a.key}`} className="ml-auto h-7 w-20 text-right" inputMode="decimal"
              defaultValue={s.reference_min[a.key] ?? ""} placeholder="min" onChange={(e) => setRef(a.key, e.target.value)} />,
            a.reference_min != null ? <span key="r" className="inline-flex items-center gap-1">{minutes(a.reference_min)} <OriginBadge origin="manual" /></span> : "–",
            a.saved_min != null ? <span key="s" className={a.saved_min >= 0 ? "text-success" : "text-danger"}>{minutes(a.saved_min)} ({pct(a.saved_pct)})</span> : "–",
          ])} />
        <p className="px-5 pb-4 text-[0.714rem] text-subtle">{t("Sonstige Bereiche (Profil, Workflows, Einstellungen …): {m} – nicht im Vergleich enthalten.", { m: minutes(r.other_min) })}</p>
      </Card>

      <Card className="col-span-12 xl:col-span-7">
        <CardHeader icon={<Coins className="size-4" />} title={t("Annahmen (manuell)")} subtitle={t("Werden lokal gespeichert und nur für diese Auswertung verwendet")} action={<OriginBadge origin="manual" />} />
        <div className="grid gap-3 px-5 pb-5 sm:grid-cols-2">
          <label className="text-[0.786rem] text-muted">{t("Stundensatz (€)")}
            <Input data-testid="impact-rate" inputMode="decimal" value={s.hourly_rate || ""} placeholder="0" onChange={(e) => setS({ ...s, hourly_rate: Math.max(0, Number(e.target.value.replace(",", ".")) || 0) })} />
          </label>
          <label className="text-[0.786rem] text-muted">{t("Sonstige Betriebskosten pro Monat (€)")}
            <Input inputMode="decimal" value={s.monthly_costs || ""} placeholder="0" onChange={(e) => setS({ ...s, monthly_costs: Math.max(0, Number(e.target.value.replace(",", ".")) || 0) })} />
          </label>
          <div className="sm:col-span-2 flex flex-wrap items-center gap-3">
            <LabeledSwitch checked={s.tracking} onChange={(v) => setS({ ...s, tracking: v })} label={t("Aktive Zeit messen (nur lokal)")} />
            <div className="ml-auto flex gap-2">
              <Button variant="ghost" size="sm" disabled={!dirty} onClick={() => setS(r.settings)}>{t("Verwerfen")}</Button>
              <Button variant="primary" size="sm" data-testid="impact-save" disabled={!dirty} onClick={() => void mutate(() => api.impactSettingsSet(s), t("Annahmen gespeichert"))}>
                <Save className="size-4" />{t("Speichern")}
              </Button>
            </div>
          </div>
        </div>
      </Card>
      <Card className="col-span-12 xl:col-span-5">
        <CardHeader icon={<Gauge className="size-4" />} title={t("Gemessene Zeit")} subtitle={t("Summe aller Bereiche im Zeitraum")} action={<OriginBadge origin="measured" />} />
        <div className="space-y-3 px-5 pb-5 text-[0.857rem]">
          <div className="flex items-center gap-2"><Clock className="size-4 text-muted" />{minutes(r.activities.reduce((a, x) => a + x.measured_min, 0) + r.other_min)}</div>
          <p className="text-[0.714rem] text-subtle">{t("Zeitraum: {n} Monat(e) für anteilige Fixkosten.", { n: num(r.period.months ?? 0) })}</p>
          <Button size="sm" variant="ghost" data-testid="impact-clear" onClick={() => void mutate(() => api.activityClear(), t("Gemessene Zeiten gelöscht"))}>
            <Trash2 className="size-3.5" />{t("Gemessene Zeiten löschen")}
          </Button>
        </div>
      </Card>
    </div>
  );
}
