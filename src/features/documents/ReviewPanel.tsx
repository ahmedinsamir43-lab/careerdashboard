/**
 * Reiter „Prüfen“ im Document Studio: Regelprüfung (immer, ohne KI) und optionales KI-Lektorat
 * (Agent „Quality Assurance“). KI-Hinweise erscheinen nur mit wörtlichem Zitat aus dem Dokument.
 */
import { useCallback, useEffect, useState } from "react";
import { CircleAlert, CircleX, Info, RefreshCw, SpellCheck } from "lucide-react";
import { Badge, Button, Spinner } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { t } from "@/lib/i18n";
import type { QaCategory, QaOutput, QaRuleIssue } from "@/lib/types";
import { JobMeta, JobStatusBadge, StreamTail } from "../ai/components";
import { isActive, useAi, useAiJob } from "../ai/store";

const CATEGORY: Record<QaCategory, string> = {
  get spelling() { return t("Rechtschreibung"); },
  get grammar() { return t("Grammatik"); },
  get style() { return t("Stil"); },
  get consistency() { return t("Konsistenz"); },
  get relevance() { return t("Bezug zur Stelle"); },
  get claim() { return t("Unbelegte Behauptung"); },
  get format() { return t("Form"); },
};

function SevIcon({ s }: { s: string }) {
  if (s === "error") return <CircleX className="mt-0.5 size-4 shrink-0 text-danger" />;
  if (s === "warning") return <CircleAlert className="mt-0.5 size-4 shrink-0 text-warning" />;
  return <Info className="mt-0.5 size-4 shrink-0 text-primary" />;
}

export function ReviewPanel({ documentId, beforeLoad, onQuote }: {
  documentId: number;
  beforeLoad: () => Promise<void>;
  /** Zitat im Editor suchen (nur visueller Editor) */
  onQuote?: (quote: string) => void;
}) {
  const toast = useApp((s) => s.toast);
  const ai = useAi((s) => s.status);
  const ready = !!ai?.reachable && !!ai.model;
  const [rules, setRules] = useState<QaRuleIssue[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useAiJob(jobId);

  const check = useCallback(async () => {
    setError(null);
    try {
      await beforeLoad();
      setRules(await api.documentCheck(documentId));
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [documentId, beforeLoad]);

  useEffect(() => {
    void check();
    let alive = true;
    api.qaLatest(documentId).then((j) => alive && j && setJobId(j.id)).catch(() => {});
    return () => {
      alive = false;
    };
  }, [check, documentId]);

  const start = async (fresh: boolean) => {
    try {
      await beforeLoad();
      const j = await api.qaEnqueue(documentId, fresh);
      setJobId(j.id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const out: QaOutput | null = job?.status === "done" ? job.output : null;

  return (
    <div className="flex flex-col gap-3 text-[0.857rem]" data-testid="review-panel">
      <section className="flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <h3 className="font-semibold">{t("Regelprüfung")}</h3>
          <Button size="sm" variant="ghost" onClick={() => void check()} aria-label={t("Erneut prüfen")}><RefreshCw className="size-3.5" /></Button>
        </div>
        {error && <p className="text-danger">{error}</p>}
        {!rules && !error && <Spinner />}
        {rules && rules.length === 0 && <p className="text-success" data-testid="review-ok">{t("Keine Auffälligkeiten.")}</p>}
        {rules && rules.length > 0 && (
          <ul className="flex flex-col gap-1.5" data-testid="review-rules">
            {rules.map((r, i) => (
              <li key={i} className="flex gap-2" data-testid="review-rule" data-severity={r.severity}>
                <SevIcon s={r.severity} />
                <span data-i18n="core">{r.message}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="text-[0.75rem] text-subtle">{t("Platzhalter, Firma/Position, Firmennamen anderer Bewerbungen, Briefdatum, Länge, doppelte Wörter, PDF-Stand.")}</p>
      </section>

      <section className="flex flex-col gap-2 border-t border-line pt-3">
        <h3 className="flex items-center gap-1.5 font-semibold"><SpellCheck className="size-4 text-ai" />{t("KI-Lektorat")}</h3>
        <p className="text-[0.75rem] text-muted">{t("Sprache, Stil, Bezug zur Stelle und Behauptungen ohne Beleg im Profil. Jeder Hinweis zitiert das Dokument wörtlich – sonst wird er verworfen. Am Dokument wird nichts geändert.")}</p>
        <Button size="sm" variant="primary" data-testid="qa-start" disabled={!ready || isActive(job?.status)} onClick={() => void start(false)}
          title={ready ? undefined : t("Lokale KI (Ollama) ist nicht bereit – siehe Einstellungen")}>
          {t("Lektorat starten")}
        </Button>
        {!ready && <p className="text-[0.75rem] text-subtle">{t("Lokale KI nicht bereit – die Regelprüfung oben funktioniert trotzdem.")}</p>}
        {job && (
          <div className="rounded-xl border border-ai/40 bg-ai/5 p-2.5" data-testid="qa-result">
            <div className="flex items-center gap-2"><JobStatusBadge status={job.status} />
              {isActive(job.status) && <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void api.aiCancel(job.id).catch(() => {})}>{t("Abbrechen")}</Button>}
            </div>
            {isActive(job.status) && <StreamTail id={job.id} />}
            {job.error && <p className="mt-1 text-[0.786rem] text-danger">{job.error}</p>}
            {out && (
              <div className="mt-2 flex flex-col gap-2">
                {out.summary && <p className="text-[0.786rem]">{out.summary}</p>}
                {out.issues.length === 0 && <p className="text-[0.786rem] text-subtle">{t("Keine Hinweise.")}</p>}
                <ul className="flex flex-col gap-2" data-testid="qa-issues">
                  {out.issues.map((x, i) => (
                    <li key={i} className="rounded-lg bg-bg/50 p-2 text-[0.786rem]" data-testid="qa-issue">
                      <div className="flex items-start gap-2">
                        <SevIcon s={x.severity} />
                        <div className="flex min-w-0 flex-1 flex-col gap-1">
                          <Badge className="self-start">{CATEGORY[x.category] ?? x.category}</Badge>
                          <button type="button" className="text-left italic text-muted hover:text-fg disabled:cursor-default" disabled={!onQuote} onClick={() => onQuote?.(x.quote)}
                            title={onQuote ? t("Im Dokument markieren") : undefined}>„{x.quote}“</button>
                          <span>{x.message}</span>
                          {x.suggestion && <span className="text-ai">→ {x.suggestion}</span>}
                        </div>
                      </div>
                    </li>
                  ))}
                </ul>
                {!!out._warnings?.length && <ul className="space-y-0.5 text-[0.75rem] text-warning">{out._warnings.map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
                <JobMeta job={job} />
                <Button size="sm" variant="ghost" className="self-end" onClick={() => void start(true)}><RefreshCw className="size-3.5" />{t("Neu prüfen")}</Button>
              </div>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
