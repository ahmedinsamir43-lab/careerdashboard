/** Profil-Matching (P4–P7) und Job-Analyse (J2) für Bewerbungen bzw. Stellen. */
import { BadgeCheck, Brain, CircleAlert, Lightbulb, RefreshCw, Sparkles, Target } from "lucide-react";
import { useMemo, useState } from "react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { MatchRequirement, ReqStatus } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, EmptyState, Progress, Spinner, Tooltip, cn } from "@/components/ui";
import { t } from "@/lib/i18n";
import { AiAvailability, JobMeta, JobStatusBadge, StreamTail } from "./components";
import { isActive, useAi, useAiJob } from "./store";

const REQ: Record<ReqStatus, { label: string; color: string }> = {
  met: { get label() { return t("erfüllt"); }, color: "var(--c-success)" },
  partial: { get label() { return t("teilweise"); }, color: "var(--c-warning)" },
  missing: { get label() { return t("nicht belegt"); }, color: "var(--c-danger)" },
};
const catLabel = (c: string): string =>
  ({ domain: t("Fachkompetenz"), experience: t("Erfahrung"), technical: t("Technik"), education: t("Ausbildung"), soft: t("Soft Skills"), other: t("Sonstiges") } as Record<string, string>)[c] ?? c;

const pct = (v: number | null | undefined) => (v == null ? "–" : `${Math.round(v)} %`);
const scoreTone = (v: number | null | undefined) => (v == null ? "var(--c-subtle)" : v >= 75 ? "var(--c-success)" : v >= 50 ? "var(--c-warning)" : "var(--c-danger)");

function ScoreTile({ label, value, hint, strong }: { label: string; value: number | null | undefined; hint: string; strong?: boolean }) {
  return (
    <Tooltip content={hint}>
      <div className={cn("rounded-xl border border-line px-3 py-2", strong && "border-primary/50 bg-primary/5")}>
        <p className="text-[0.714rem] text-muted">{label}</p>
        <p className="text-[1.25rem] font-semibold tabular-nums" style={{ color: scoreTone(value) }}>{pct(value)}</p>
      </div>
    </Tooltip>
  );
}

export function MatchingPanel({ subjectType, id, hasText }: { subjectType: "application" | "job"; id: number; hasText: boolean }) {
  const version = useAi((s) => s.version);
  const { data: m, loading } = useData(() => api.matchLatest(subjectType, id), [subjectType, id, version]);
  const ai = useAi((s) => s.status);
  const aiReady = !!ai?.reachable && !!ai.model;
  const [busy, setBusy] = useState<"rule" | "ai" | null>(null);
  const run = async (kind: "rule" | "ai") => {
    setBusy(kind);
    await mutate(() => (kind === "rule" ? api.matchAnalyze(subjectType, id) : api.matchAi(subjectType, id)), kind === "rule" ? t("Matching aktualisiert") : t("KI-Einschätzung eingereiht"));
    setBusy(null);
  };
  const aiOut = m?.ai?.status === "done" ? m.ai.output : null;
  const aiById = useMemo(() => new Map((aiOut?.assessments ?? []).map((a) => [a.id, a])), [aiOut]);

  if (loading && m === undefined) return <div className="grid h-32 place-items-center"><Spinner /></div>;
  return (
    <div className="space-y-4" data-testid="matching">
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="primary" size="sm" loading={busy === "rule"} disabled={!hasText} onClick={() => void run("rule")}><RefreshCw className="size-3.5" />{m ? t("Neu analysieren") : t("Matching analysieren")}</Button>
        <Button size="sm" loading={busy === "ai"} disabled={!hasText || !aiReady || isActive(m?.ai?.status)} onClick={() => void run("ai")}><Sparkles className="size-3.5 text-ai" />{t("KI-Einschätzung")}</Button>
        {m && <span className="ml-auto text-[0.75rem] text-subtle">{t("Stand {d} · {m}", { d: fmtDateTime(m.created_at), m: m.report.method })}</span>}
      </div>
      {!hasText && <p className="rounded-lg bg-hover px-3 py-2 text-[0.786rem] text-muted">{t("Für das Matching wird der Text der Stellenanzeige benötigt (Reiter „Stellenanzeige“).")}</p>}
      {!aiReady && hasText && <AiAvailability compact />}

      {!m ? (
        hasText && <EmptyState icon={<Target className="size-6" />} title={t("Noch keine Analyse")}>{t("Regelbasiertes Matching gegen dein Master-Profil – deterministisch, ohne KI.")}</EmptyState>
      ) : (
        <>
          <div className="grid grid-cols-3 gap-2">
            <ScoreTile label={t("Regelbasiert")} value={m.rule_score} hint={t("Deterministisch aus Anforderungen und Profilbelegen (gewichtete Kategorien)")} />
            <ScoreTile label={t("KI-Einschätzung")} value={m.ai_score} hint={t("Aus den KI-Bewertungen je Anforderung berechnet; Belege werden gegen das Profil geprüft")} />
            <ScoreTile label={t("Hybrid (60/40)")} value={m.hybrid_score} strong hint={t("60 % regelbasiert + 40 % KI. Ohne KI-Teil kein Hybrid-Wert.")} />
          </div>
          <p className="text-[0.714rem] text-subtle">{t("Profil-Passung aus deinen eigenen Angaben – kein externer „ATS-Score“ und keine Zusage über Auswahlverfahren.")}</p>

          {m.ai && (
            <div className="rounded-xl border border-ai/40 bg-ai/5 p-3">
              <div className="flex items-center gap-2">
                <Brain className="size-4 text-ai" />
                <span className="text-[0.857rem] font-medium">{t("KI-Einschätzung")}</span>
                <JobStatusBadge status={m.ai.status} />
                <span className="ml-auto"><JobMeta job={{ model: m.ai.model, tokens_in: m.ai.tokens_in, tokens_out: m.ai.tokens_out, duration_ms: m.ai.duration_ms, cached: false, cost_eur: 0 }} /></span>
              </div>
              {isActive(m.ai.status) && <StreamTail id={m.ai.job_id} />}
              {m.ai.error && <p className="mt-1 text-[0.786rem] text-danger">{m.ai.error}</p>}
              {aiOut && (
                <>
                  {aiOut.summary && <p className="mt-1.5 text-[0.857rem]">{aiOut.summary}</p>}
                  <p className="mt-1 text-[0.75rem] text-subtle">{t("Gesamturteil des Modells: {n} % (nur Information, nicht in den Score eingerechnet)", { n: aiOut.overall })}</p>
                  {!!aiOut._warnings?.length && <ul className="mt-1.5 space-y-0.5 text-[0.75rem] text-warning">{aiOut._warnings.map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
                </>
              )}
            </div>
          )}

          <section>
            <h4 className="mb-2 text-[0.786rem] font-medium text-muted">{t("Kategorien")}</h4>
            <ul className="grid grid-cols-2 gap-x-5 gap-y-2">
              {m.report.categories.map((c) => (
                <li key={c.key}>
                  <div className="flex justify-between text-[0.786rem]"><span>{c.label} <span className="text-subtle">{t("· Gewicht {w} · {n} Anf.", { w: c.weight, n: c.count })}</span></span><b className="tabular-nums">{c.score == null ? t("nicht bewertet") : pct(c.score)}</b></div>
                  <Progress value={(c.score ?? 0) / 100} color={scoreTone(c.score)} className={cn(c.score == null && "opacity-30")} />
                </li>
              ))}
            </ul>
          </section>

          <section>
            <h4 className="mb-2 text-[0.786rem] font-medium text-muted">{t("Kompetenzmatrix ({n} Anforderungen)", { n: m.report.requirements.length })}</h4>
            {!m.report.requirements.length ? <p className="text-[0.786rem] text-subtle">{t("Keine Anforderungen erkannt.")}</p> : (
              <ul className="divide-y divide-line rounded-xl border border-line" data-testid="requirements">
                {m.report.requirements.map((r) => <RequirementRow key={r.id} r={r} ai={aiById.get(r.id)} />)}
              </ul>
            )}
          </section>

          {m.report.keywords.length > 0 && (
            <section>
              <h4 className="mb-2 text-[0.786rem] font-medium text-muted">{t("Keywords der Anzeige")}</h4>
              <div className="flex flex-wrap gap-1.5">
                {m.report.keywords.map(([k, ok]) => <Badge key={k} color={ok ? "var(--c-success)" : undefined}>{ok ? "✓ " : ""}{k}</Badge>)}
              </div>
            </section>
          )}

          {(m.report.missing_must.length > 0 || m.report.suggestions.length > 0 || m.report.notes.length > 0) && (
            <section className="space-y-2">
              {m.report.missing_must.length > 0 && (
                <div className="rounded-lg bg-danger/10 px-3 py-2 text-[0.786rem]">
                  <p className="flex items-center gap-1.5 font-medium text-danger"><CircleAlert className="size-3.5" />{t("Nicht belegte Pflichtanforderungen")}</p>
                  <ul className="mt-1 list-disc pl-5 text-muted">{m.report.missing_must.map((x) => <li key={x}>{x}</li>)}</ul>
                </div>
              )}
              {m.report.suggestions.length > 0 && (
                <div className="rounded-lg bg-hover px-3 py-2 text-[0.786rem]">
                  <p className="flex items-center gap-1.5 font-medium"><Lightbulb className="size-3.5 text-warning" />{t("Vorschläge")}</p>
                  <ul className="mt-1 list-disc pl-5 text-muted">{m.report.suggestions.map((x) => <li key={x}>{x}</li>)}</ul>
                </div>
              )}
              {m.report.notes.map((n) => <p key={n} className="text-[0.786rem] text-subtle">{n}</p>)}
            </section>
          )}
        </>
      )}
    </div>
  );
}

function RequirementRow({ r, ai }: { r: MatchRequirement; ai?: { status: ReqStatus; evidence: string; reasoning?: string; evidence_verified?: boolean } }) {
  return (
    <li className="px-3 py-2 text-[0.786rem]">
      <div className="flex items-start gap-2">
        <span className="min-w-0 flex-1">{r.text}</span>
        <Badge>{r.must ? t("Pflicht") : t("Kann")}</Badge>
        <Badge>{catLabel(r.category)}</Badge>
        <Badge color={REQ[r.status].color}>{REQ[r.status].label}</Badge>
      </div>
      {r.evidence.length > 0 && <p className="mt-0.5 text-subtle">{t("Beleg: {e}", { e: r.evidence.join("; ") })}</p>}
      {ai && (
        <p className="mt-0.5 flex items-center gap-1 text-subtle">
          <Sparkles className="size-3 text-ai" /> {t("KI:")} <span style={{ color: REQ[ai.status].color }}>{REQ[ai.status].label}</span>
          {ai.evidence && <>– „{ai.evidence}“ {ai.evidence_verified ? <BadgeCheck className="size-3 text-success" aria-label={t("Beleg im Profil gefunden")} /> : <span className="text-warning">{t("(nicht im Profil gefunden)")}</span>}</>}
        </p>
      )}
    </li>
  );
}

// ----------------------------------------------------------------------------- Job Analyst

const listFields = (): [string, string][] => [["tasks", t("Aufgaben")], ["must_have", t("Muss-Anforderungen")], ["nice_to_have", t("Kann-Anforderungen")], ["skills", t("Skills")], ["languages", t("Sprachen")]];
const textFields = (): [string, string][] => [["title", t("Titel")], ["company", t("Unternehmen")], ["location", t("Ort")], ["remote", t("Arbeitsmodell")], ["employment_type", t("Anstellung")], ["seniority", t("Level")], ["salary", t("Gehalt")], ["deadline", t("Frist")], ["contact", t("Kontakt")]];
const remoteLabel = (r: string): string =>
  ({ onsite: t("vor Ort"), hybrid: t("hybrid"), remote: t("remote"), unknown: t("unbekannt") } as Record<string, string>)[r] ?? r;

/** Strukturierte Extraktion einer Anzeige (Agent job_analyst). Ergebnis ist ein Vorschlag zur Prüfung. */
export function JobAnalyst({ refType, refId, text }: { refType: "application" | "job"; refId: number; text: string }) {
  const version = useAi((s) => s.version);
  const ai = useAi((s) => s.status);
  const toast = useApp((s) => s.toast);
  const { data: jobs } = useData(() => api.aiJobs({ refType, refId, limit: 20 }), [refType, refId, version]);
  const last = jobs?.find((j) => j.agent === "job_analyst");
  const job = useAiJob(last?.id ?? null);
  const start = async () => {
    try {
      await api.aiEnqueue("job_analyst", { text }, { refType, refId });
      useApp.getState().invalidate();
    } catch (e) {
      toast("error", (e as { message?: string }).message ?? String(e));
    }
  };
  const out = job?.status === "done" ? job.output : null;
  return (
    <div className="rounded-xl border border-line p-3" data-testid="job-analyst">
      <div className="flex items-center gap-2">
        <Sparkles className="size-4 text-ai" />
        <span className="text-[0.857rem] font-medium">{t("Job Analyst")}</span>
        {job && <JobStatusBadge status={job.status} />}
        <Button size="sm" className="ml-auto" disabled={text.trim().length < 40 || !ai?.reachable || !ai.model || isActive(job?.status)} onClick={() => void start()}>
          {job ? t("Erneut analysieren") : t("Mit KI strukturieren")}
        </Button>
      </div>
      {!job && <p className="mt-1 text-[0.75rem] text-subtle">{t("Extrahiert Aufgaben, Muss-/Kann-Anforderungen, Skills und Rahmendaten. Nicht in der Anzeige belegte Angaben werden verworfen.")}</p>}
      {job && isActive(job.status) && <StreamTail id={job.id} />}
      {job?.error && <p className="mt-1 text-[0.786rem] text-danger">{job.error}</p>}
      {out && (
        <div className="mt-2 space-y-2 text-[0.786rem]">
          <JobMeta job={job!} />
          <dl className="grid grid-cols-3 gap-x-3 gap-y-1">
            {textFields().filter(([k]) => out[k] && out[k] !== "unknown").map(([k, l]) => (
              <div key={k}><dt className="text-subtle">{l}</dt><dd>{k === "remote" ? remoteLabel(out[k]) : out[k]}</dd></div>
            ))}
          </dl>
          {listFields().filter(([k]) => out[k]?.length).map(([k, l]) => (
            <div key={k}>
              <p className="text-subtle">{l}</p>
              <ul className="list-disc pl-5">{(out[k] as string[]).map((x, i) => <li key={i}>{x}</li>)}</ul>
            </div>
          ))}
          {!!out._warnings?.length && <ul className="space-y-0.5 text-warning">{(out._warnings as string[]).map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
          <p className="text-[0.714rem] text-subtle">{t("KI-Extraktion – bitte mit dem Originaltext abgleichen.")}</p>
        </div>
      )}
    </div>
  );
}
