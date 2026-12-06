import { Bot, CalendarRange, Clock, Gauge, Layers, ListChecks, Sparkles, Target, Workflow } from "lucide-react";
import { useApp } from "@/store";
import { Timeline } from "./Timeline";
import type { AnGroup, AnReport } from "@/lib/types";
import { Badge, Card, CardHeader } from "@/components/ui";
import { t } from "@/lib/i18n";
import { statusMeta } from "@/lib/domain/status";
import { Bar, OriginBadge, Stat, Table, num, pct } from "./shared";

function groupRows(g: AnGroup[]) {
  return g.map((r) => [r.label === "ohne Angabe" ? t("ohne Angabe") : r.label, r.total, r.submitted, r.interview, pct(r.interview_rate)]);
}

/** B1: Funnel, Quoten, Branchen, Stellen, Matching, Skill-Gaps, Prozesszeiten, Automatisierung. */
export function Overview({ r, range, onRange }: { r: AnReport; range: { from: string | null; to: string | null }; onRange: (r: { from: string | null; to: string | null }) => void }) {
  const first = r.funnel[0]?.count ?? 0;
  const iv = r.funnel.find((f) => f.status === "interview");
  const off = r.funnel.find((f) => f.status === "offer");
  const head = [t("Gruppe"), t("Gesamt"), t("Versendet"), t("Interview"), t("Interviewquote")];
  const slim = useApp((s) => s.slim);
  const a = r.applications;
  return (
    <div className="grid grid-cols-12 gap-4" data-testid="an-overview">
      <Stat className="col-span-6 xl:col-span-3" label={t("Verschickt")} value={a.submitted} sub={t("{n} Bewerbungen insgesamt", { n: a.total })} origin="measured" testid="an-sent" />
      <Stat className="col-span-6 xl:col-span-3" label={t("Einladungen")} value={a.invited} sub={t("Quote {p} · {n} mit Gespräch · {m} mit 2. Gespräch", { p: pct(a.invite_rate), n: a.interviews, m: a.second_interviews })} origin="measured" testid="an-invited" />
      <Stat className="col-span-6 xl:col-span-3" label={t("Absagen")} value={a.rejected} sub={t("{d} direkt · {g} nach Telefonat/Gespräch", { d: a.rejected_direct, g: a.rejected_after_invite })} origin="measured" testid="an-rejected" />
      <Stat className="col-span-6 xl:col-span-3" label={t("Noch offen")} value={a.open} sub={t("ohne endgültige Antwort")} origin="measured" testid="an-open" />
      <Card className="col-span-12">
        <CardHeader icon={<CalendarRange className="size-4" />} title={t("Verlauf je Monat")} subtitle={t("Nach Monat des Versands: wie viele Bewerbungen verschickt wurden und wie viele davon bisher zu einer Einladung oder Absage führten")} action={<OriginBadge origin="measured" />} />
        <div data-testid="an-timeline"><Timeline data={r.timeline} range={range} onRange={onRange} /></div>
      </Card>
      {!slim && <>
      <Stat className="col-span-6 xl:col-span-2" label={t("Bewerbungen")} value={r.applications.total} sub={t("{n} versendet", { n: r.applications.submitted })} origin="measured" testid="an-total" />
      <Stat className="col-span-6 xl:col-span-2" label={t("Interviewquote")} value={pct(iv?.rate)} sub={t("{n} bis Interview", { n: iv?.count ?? 0 })} origin="measured" testid="an-iv-rate" />
      <Stat className="col-span-6 xl:col-span-2" label={t("Angebotsquote")} value={pct(off?.rate)} sub={t("{n} Angebot(e)", { n: off?.count ?? 0 })} origin="measured" />
      <Stat className="col-span-6 xl:col-span-2" label={t("Absagen")} value={r.applications.rejected} sub={t("Status „Absage“")} origin="measured" />
      <Stat className="col-span-6 xl:col-span-2" label={t("Ø Matching")} value={r.matching.avg != null ? `${num(r.matching.avg, 0)} %` : "–"} sub={t("{n} bewertet", { n: r.matching.scored })} origin="measured" />
      <Stat className="col-span-6 xl:col-span-2" label={t("Automatisierungsgrad")} value={pct(r.automation.rate)} sub={t("{a} von {b} Einträgen automatisch", { a: r.automation.automated, b: r.automation.total })} origin="measured" testid="an-auto-rate" />
      </>}

      <Card className="col-span-12 xl:col-span-6">
        <CardHeader icon={<Gauge className="size-4" />} title={t("Funnel")} subtitle={t("Versendete Bewerbungen, die die Stufe mindestens erreicht haben (aus Statushistorie)")} />
        <div className="space-y-2 px-5 pb-5" data-testid="an-funnel">
          {r.funnel.map((f) => (
            <div key={f.status} className="grid grid-cols-[120px_1fr_90px] items-center gap-3 text-[0.786rem]">
              <span className="text-muted">{statusMeta(f.status).label}</span>
              <Bar value={f.count} max={Math.max(1, first)} color={statusMeta(f.status).color} />
              <span className="text-right tabular-nums"><b>{f.count}</b> <span className="text-subtle">{pct(f.rate)}</span></span>
            </div>
          ))}
        </div>
      </Card>

      <Card className="col-span-12 xl:col-span-6">
        <CardHeader icon={<Clock className="size-4" />} title={t("Prozesszeiten")} subtitle={t("Tage zwischen Ereignissen der Statushistorie")} action={<OriginBadge origin="measured" />} />
        <Table testid="an-process" empty={t("Noch keine Daten.")} head={[t("Abschnitt"), t("Ø Tage"), t("Median"), t("Fälle")]}
          rows={r.process.map((p) => [processLabel(p.key, p.label), num(p.avg), num(p.median), p.n])} />
      </Card>

      <Card className="col-span-12 xl:col-span-4">
        <CardHeader icon={<Layers className="size-4" />} title={t("Branchen")} subtitle={t("Aus dem Feld „Branche“ des Unternehmens")} />
        <Table testid="an-industries" empty={t("Noch keine Bewerbungen im Zeitraum.")} head={head} rows={groupRows(r.industries)} />
      </Card>
      <Card className="col-span-12 xl:col-span-4">
        <CardHeader icon={<ListChecks className="size-4" />} title={t("Stellen")} subtitle={t("Gruppiert nach Bezeichnung (ohne Genderzusätze)")} />
        <Table testid="an-positions" empty={t("Noch keine Bewerbungen im Zeitraum.")} head={head} rows={groupRows(r.positions)} />
      </Card>
      <Card className="col-span-12 xl:col-span-4">
        <CardHeader icon={<Target className="size-4" />} title={t("Quellen")} subtitle={t("Wo die Stelle gefunden wurde")} />
        <Table empty={t("Noch keine Bewerbungen im Zeitraum.")} head={head} rows={groupRows(r.sources)} />
      </Card>

      {!slim && <>
      <Card className="col-span-12 xl:col-span-6">
        <CardHeader icon={<Sparkles className="size-4" />} title={t("Matching-Score und Ergebnis")}
          subtitle={t("Interviewquote je Score-Band – Zusammenhang, keine Ursache; bei kleinen Fallzahlen nur Tendenz")} action={<OriginBadge origin="measured" />} />
        <Table testid="an-bands" empty="" head={[t("Score"), t("Bewerbungen"), t("Versendet"), t("Interview"), t("Interviewquote")]}
          rows={r.matching.bands.map((b) => [b.label, b.total, b.submitted, b.interview, pct(b.interview_rate)])} />
        {r.matching.unscored > 0 && <p className="px-5 pb-4 text-[0.714rem] text-subtle">{t("{n} Bewerbung(en) ohne Matching-Score", { n: r.matching.unscored })}</p>}
      </Card>

      <Card className="col-span-12 xl:col-span-6">
        <CardHeader icon={<Target className="size-4" />} title={t("Skill-Gaps")}
          subtitle={t("Häufigste nicht oder nur teilweise belegte Anforderungen aus {n} Matching-Bericht(en)", { n: r.skill_gaps.reports })} action={<OriginBadge origin="measured" />} />
        <div className="px-5 pb-4" data-testid="an-gaps">
          {!r.skill_gaps.items.length && <p className="text-[0.857rem] text-muted">{t("Keine Lücken gefunden – oder noch kein Matching ausgeführt.")}</p>}
          <ul className="space-y-1.5">
            {r.skill_gaps.items.map((g) => (
              <li key={g.text} className="flex items-center gap-2 text-[0.786rem]">
                <span className="min-w-0 flex-1 truncate" title={g.text}>{g.text}</span>
                {g.must && <Badge color="var(--c-danger)">{t("Pflicht")}</Badge>}
                <span className="w-28 shrink-0 text-right text-subtle tabular-nums">{t("{m}× fehlt · {p}× teilw.", { m: g.missing, p: g.partial })}</span>
              </li>
            ))}
          </ul>
        </div>
      </Card>

      <Card className="col-span-12">
        <CardHeader icon={<Workflow className="size-4" />} title={t("Automatisierte Aufgaben")} subtitle={t("Von Workflows oder Regeln erzeugte bzw. ausgeführte Einträge im Verhältnis zu allen Einträgen dieser Art")} action={<OriginBadge origin="measured" />} />
        <div className="grid gap-4 px-5 pb-5 xl:grid-cols-[2fr_1fr]">
          <div data-testid="an-automation">
            {r.automation.parts.map((p) => (
              <div key={p.key} className="grid grid-cols-[170px_1fr_90px] items-center gap-3 py-1 text-[0.786rem]">
                <span className="text-muted">{t(p.label)}</span>
                <Bar value={p.auto} max={Math.max(1, p.total)} color="var(--c-ai)" />
                <span className="text-right tabular-nums">{p.auto} / {p.total}</span>
              </div>
            ))}
          </div>
          <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-[0.786rem]">
            <dt className="text-muted">{t("Workflow-Läufe ok / Fehler")}</dt><dd className="text-right tabular-nums">{r.automation.workflow_runs.ok} / {r.automation.workflow_runs.error}</dd>
            <dt className="text-muted">{t("Statuswechsel manuell / Regel / Workflow")}</dt>
            <dd className="text-right tabular-nums">{r.automation.status_changes.manual} / {r.automation.status_changes.rule} / {r.automation.status_changes.workflow}</dd>
            <dt className="text-muted">{t("E-Mails regelbasiert klassifiziert")}</dt><dd className="text-right tabular-nums">{r.automation.emails_classified}</dd>
            <dt className="flex items-center gap-1 text-muted"><Bot className="size-3.5" />{t("KI-Aufträge erledigt")}</dt><dd className="text-right tabular-nums">{r.automation.ai_jobs}</dd>
            <dt className="text-muted">{t("Suchläufe / neue Stellen")}</dt><dd className="text-right tabular-nums">{r.automation.search.runs} / {r.automation.search.new_jobs}</dd>
          </dl>
        </div>
      </Card>
      </>}
    </div>
  );
}

/** Prozessabschnitte aus `analytics.rs` (Schlüssel stabil, Bezeichnung zur Laufzeit übersetzt). */
function processLabel(key: string, fallback: string): string {
  switch (key) {
    case "draft_to_sent": return t("Anlage → Versand");
    case "sent_to_response": return t("Versand → erste Rückmeldung");
    case "sent_to_interview": return t("Versand → Interview");
    case "interview_to_offer": return t("Interview → Angebot");
    case "sent_to_rejection": return t("Versand → Absage");
    default: return fallback;
  }
}
