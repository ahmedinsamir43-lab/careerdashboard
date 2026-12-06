import { useEffect, useState } from "react";
import { CalendarClock, MessagesSquare } from "lucide-react";
import { api } from "@/lib/api";
import { statusMeta } from "@/lib/domain/status";
import { fmtDateTime } from "@/lib/domain/format";
import type { IvOverviewRow } from "@/lib/types";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Badge, Button, EmptyState, Select, Spinner, Tabs } from "@/components/ui";
import { ResearchView } from "./Research";
import { QuestionsView } from "./Questions";
import { PrepView } from "./Prep";
import { SimulatorView } from "./Simulator";
import { scoreColor } from "./iv";
import { t } from "@/lib/i18n";

type Tab = "research" | "questions" | "prep" | "simulator";

/**
 * Interview Center (Phase 6): quellenbasierte Unternehmensrecherche, Fragen mit STAR-Antworten,
 * Selbstpräsentation und Interview-Simulator. Alles lokal und deterministisch; KI nur ergänzend.
 */
export function InterviewCenter() {
  const appId = useApp((s) => s.interviewAppId);
  const setApp = (id: number | null) => useApp.setState({ interviewAppId: id });
  const navigate = useApp((s) => s.navigate);
  const [tab, setTab] = useState<Tab>("research");
  const overview = useData(() => api.interviewOverview(), []);
  const rows = overview.data ?? [];
  const row: IvOverviewRow | undefined = rows.find((r) => r.id === appId);

  // Ohne Auswahl: erste Bewerbung (Interviewphase zuerst, vom Backend sortiert)
  useEffect(() => {
    if (overview.data && overview.data.length && !overview.data.some((r) => r.id === appId)) setApp(overview.data[0].id);
  }, [overview.data, appId]);

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mb-5 flex flex-wrap items-end gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[1.5rem] font-semibold tracking-tight">Interview Center</h1>
          <p className="text-[0.857rem] text-muted">
            {t("Unternehmensrecherche mit Quellen, Fragen mit STAR-Antworten, Selbstpräsentation und Simulator. Inhalte stammen aus Ihren Daten und belegten Quellen – nichts wird erfunden; Bewertungen sind als Heuristik gekennzeichnet.")}
          </p>
        </div>
        {rows.length > 0 && (
          <div className="flex items-center gap-2">
            <label htmlFor="iv-app" className="text-[0.786rem] text-muted">{t("Bewerbung")}</label>
            <Select id="iv-app" data-testid="iv-app" className="w-80" value={appId ?? ""} onChange={(e) => setApp(Number(e.target.value))}>
              {rows.map((r) => (
                <option key={r.id} value={r.id}>{r.company} – {r.position} ({statusMeta(r.status).label})</option>
              ))}
            </Select>
          </div>
        )}
      </div>

      {overview.loading && !overview.data ? (
        <div className="grid place-items-center py-16"><Spinner /></div>
      ) : !row ? (
        <EmptyState icon={<MessagesSquare className="size-6" />} title={t("Noch keine Bewerbung")} action={<Button variant="primary" onClick={() => navigate("applications")}>{t("Zu den Bewerbungen")}</Button>}>
          {t("Legen Sie eine Bewerbung an. Recherche, Fragen und Simulator beziehen sich immer auf eine Bewerbung und deren Unternehmen.")}
        </EmptyState>
      ) : (
        <>
          <div className="mb-4 flex flex-wrap items-center gap-2 text-[0.786rem]" data-testid="iv-status">
            <Badge color={statusMeta(row.status).color}>{statusMeta(row.status).label}</Badge>
            {row.next_interview && <Badge color="var(--c-primary)"><CalendarClock className="size-3" />{t("Interview {date}", { date: fmtDateTime(row.next_interview) })}</Badge>}
            <Badge>{t("{n} Fragen · {done} vorbereitet", { n: row.questions, done: row.answered })}</Badge>
            <Badge>{row.research_at ? t("Recherche vom {date}", { date: fmtDateTime(row.research_at) }) : t("Noch keine Recherche")}</Badge>
            {row.last_score != null && <Badge color={scoreColor(row.last_score)}>{t("Letzte Simulation {score} / 100 (Heuristik)", { score: Math.round(row.last_score) })}</Badge>}
          </div>
          <Tabs<Tab>
            className="mb-5"
            value={tab}
            onChange={setTab}
            items={[
              { id: "research", label: t("Recherche") },
              { id: "questions", label: t("Fragen & Antworten") },
              { id: "prep", label: t("Selbstpräsentation") },
              { id: "simulator", label: t("Simulator") },
            ]}
          />
          {tab === "research" && <ResearchView key={row.company_id} row={row} />}
          {tab === "questions" && <QuestionsView key={row.id} row={row} />}
          {tab === "prep" && <PrepView key={row.id} row={row} />}
          {tab === "simulator" && <SimulatorView key={row.id} row={row} />}
        </>
      )}
    </div>
  );
}
