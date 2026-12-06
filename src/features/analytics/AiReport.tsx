/** KI-Bericht zu den Kennzahlen (Agent „Analytics“): jede Aussage mit Kennzahlbeleg, unbelegte Zahlen entfernt. */
import { useEffect, useState } from "react";
import { RefreshCw, Sparkles } from "lucide-react";
import { Button, Card, CardHeader } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { t } from "@/lib/i18n";
import { useApp } from "@/store";
import type { AnalyticsAiOutput } from "@/lib/types";
import { JobMeta, JobStatusBadge, StreamTail } from "../ai/components";
import { isActive, useAi, useAiJob } from "../ai/store";

export function AiReport({ from, to }: { from: string | null; to: string | null }) {
  const toast = useApp((s) => s.toast);
  const ai = useAi((s) => s.status);
  const ready = !!ai?.reachable && !!ai.model;
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useAiJob(jobId);

  useEffect(() => {
    let alive = true;
    api.analyticsAiLatest().then((j) => alive && j && setJobId(j.id)).catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const start = async (fresh: boolean) => {
    try {
      setJobId((await api.analyticsAiEnqueue(from, to, fresh)).id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const out: AnalyticsAiOutput | null = job?.status === "done" ? job.output : null;
  const refs = (r: string[]) => <span className="text-[0.714rem] text-ai"> [{r.join(", ")}]</span>;

  return (
    <Card className="col-span-12" data-testid="an-ai">
      <CardHeader icon={<Sparkles className="size-4 text-ai" />} title={t("KI-Bericht")}
        subtitle={t("Text der lokalen KI zu den berechneten Kennzahlen – Aussagen ohne Kennzahlbeleg oder mit fremden Zahlen werden entfernt")}
        action={<Button size="sm" variant="primary" data-testid="an-ai-start" disabled={!ready || isActive(job?.status)} onClick={() => void start(false)}>{t("Bericht erstellen")}</Button>} />
      <div className="space-y-2 px-5 pb-5 text-[0.857rem]">
        {!ready && <p className="text-[0.786rem] text-subtle">{t("Lokale KI nicht bereit – alle Kennzahlen oben sind ohne KI berechnet.")}</p>}
        {job && (
          <div data-testid="an-ai-result">
            <div className="flex items-center gap-2"><JobStatusBadge status={job.status} /></div>
            {isActive(job.status) && <StreamTail id={job.id} />}
            {job.error && <p className="text-danger">{job.error}</p>}
            {out && (
              <div className="mt-2 space-y-2">
                {out.summary && <p>{out.summary}</p>}
                {out.insights.length > 0 && (
                  <><h4 className="font-semibold">{t("Beobachtungen")}</h4>
                    <ul className="list-disc space-y-1 pl-5" data-testid="an-ai-insights">{out.insights.map((x, i) => <li key={i}>{x.text}{refs(x.refs)}</li>)}</ul></>
                )}
                {out.next_steps.length > 0 && (
                  <><h4 className="font-semibold">{t("Nächste Schritte")}</h4>
                    <ul className="list-disc space-y-1 pl-5">{out.next_steps.map((x, i) => <li key={i}>{x.text}{refs(x.refs)}</li>)}</ul></>
                )}
                {!!out._warnings?.length && <ul className="space-y-0.5 text-[0.75rem] text-warning">{out._warnings.map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
                <div className="flex items-center gap-2">
                  <JobMeta job={job} />
                  <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void start(true)}><RefreshCw className="size-3.5" />{t("Neu")}</Button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </Card>
  );
}
