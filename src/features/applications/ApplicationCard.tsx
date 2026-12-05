import { CalendarClock, Files, Flag, ListTodo, MapPin, StickyNote, TriangleAlert } from "lucide-react";
import type { ApplicationOverview } from "@/lib/types";
import { MAX_STAGE, REMOTE_LABELS, statusMeta } from "@/lib/domain/status";
import { fmtDateTime, fmtShortDate, relativeDays, todayIso } from "@/lib/domain/format";
import { Badge, Progress, Tooltip, cn } from "@/components/ui";
import { t } from "@/lib/i18n";

const AVATAR_COLORS = ["#3478F6", "#8B5CF6", "#06B6D4", "#22C55E", "#F59E0B", "#EC4899", "#14B8A6", "#6366F1"];

export function CompanyAvatar({ name, size = 36 }: { name: string; size?: number }) {
  const initials = name.split(/[\s&-]+/).filter(Boolean).slice(0, 2).map((w) => w[0]!.toUpperCase()).join("") || "?";
  let hash = 0;
  for (const ch of name) hash = (hash * 31 + ch.charCodeAt(0)) | 0;
  const color = AVATAR_COLORS[Math.abs(hash) % AVATAR_COLORS.length];
  return (
    <div aria-hidden className="grid shrink-0 place-items-center rounded-[10px] font-semibold"
      style={{ width: size, height: size, fontSize: size * 0.36, background: `color-mix(in srgb, ${color} 18%, transparent)`, color }}>
      {initials}
    </div>
  );
}

export function MatchBadge({ score }: { score: number | null }) {
  if (score == null) return null;
  const color = score >= 75 ? "#22C55E" : score >= 50 ? "#F59E0B" : "#EF4444";
  return (
    <Tooltip content={t("Profil-Matching (intern berechnet – kein externer ATS-Score)")}>
      <Badge color={color} className="tabular-nums">{Math.round(score)} %</Badge>
    </Tooltip>
  );
}

export function stageProgress(app: Pick<ApplicationOverview, "status">) {
  const meta = statusMeta(app.status);
  if (meta.stage < 0) return 1;
  return meta.stage / MAX_STAGE;
}

export function ApplicationCard({ app, onOpen, dragging }: { app: ApplicationOverview; onOpen?: () => void; dragging?: boolean }) {
  const meta = statusMeta(app.status);
  const deadlineSoon = app.status === "draft" && app.deadline != null && app.deadline >= todayIso() && app.deadline <= todayIso(new Date(Date.now() + 3 * 86_400_000));
  const deadlinePassed = app.status === "draft" && app.deadline != null && app.deadline < todayIso();
  return (
    <div
      onClick={onOpen}
      onKeyDown={(e) => e.key === "Enter" && onOpen?.()}
      className={cn(
        "group cursor-pointer rounded-xl border border-line bg-card p-3 shadow-card transition-[border-color,transform,box-shadow] hover:border-line-strong",
        dragging && "rotate-[1.5deg] border-primary/50 shadow-2xl",
      )}
    >
      <div className="flex items-start gap-2.5">
        <CompanyAvatar name={app.company_name} />
        <div className="min-w-0 flex-1">
          <div className="flex items-start justify-between gap-2">
            <p className="line-clamp-2 text-[0.893rem] leading-snug font-semibold">{app.position}</p>
            {app.priority === 1 && <Flag className="mt-0.5 size-3.5 shrink-0 text-danger" aria-label={t("Hohe Priorität")} />}
          </div>
          <p className="truncate text-[0.786rem] text-muted">{app.company_name}</p>
        </div>
      </div>

      {(app.location || app.remote_type !== "onsite") && (
        <div className="mt-2.5 flex items-center gap-1 truncate text-[0.75rem] text-subtle">
          <MapPin className="size-3 shrink-0" />
          <span className="truncate">{[app.location, app.remote_type !== "onsite" ? REMOTE_LABELS[app.remote_type] : ""].filter(Boolean).join(" · ")}</span>
        </div>
      )}

      <div className="mt-3 flex items-center gap-2">
        <Progress value={stageProgress(app)} color={meta.color} className="flex-1" />
        <MatchBadge score={app.match_score} />
      </div>

      {app.next_appointment && (
        <div className="mt-2.5 flex items-center gap-1.5 rounded-lg bg-ai/10 px-2 py-1 text-[0.75rem] text-ai">
          <CalendarClock className="size-3.5" /> {fmtDateTime(app.next_appointment)}
        </div>
      )}
      {(deadlineSoon || deadlinePassed) && (
        <div className={cn("mt-2 flex items-center gap-1.5 rounded-lg px-2 py-1 text-[0.75rem]", deadlinePassed ? "bg-danger/10 text-danger" : "bg-warning/10 text-warning")}>
          <TriangleAlert className="size-3.5" /> {deadlinePassed ? t("Frist abgelaufen") : t("Frist {when}", { when: relativeDays(app.deadline) })}
        </div>
      )}

      <div className="mt-2.5 flex items-center gap-3 text-[0.75rem] text-subtle">
        <span className="tabular-nums">{app.applied_on ? t("Beworben {date}", { date: fmtShortDate(app.applied_on) }) : t("Erstellt {date}", { date: fmtShortDate(app.created_at) })}</span>
        <span className="flex-1" />
        {app.open_tasks > 0 && (
          <span className="flex items-center gap-1" title={t("{n} offene Aufgabe(n)", { n: app.open_tasks })}>
            <ListTodo className="size-3.5" /> {app.open_tasks}
          </span>
        )}
        {app.documents_count > 0 && (
          <span className="flex items-center gap-1" title={t("{n} Dokument(e)", { n: app.documents_count })}>
            <Files className="size-3.5" /> {app.documents_count}
          </span>
        )}
        {app.notes_count > 0 && (
          <span className="flex items-center gap-1" title={t("{n} Notiz(en)", { n: app.notes_count })}>
            <StickyNote className="size-3.5" /> {app.notes_count}
          </span>
        )}
      </div>
    </div>
  );
}
