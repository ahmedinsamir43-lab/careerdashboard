import {
  Bell, Bot, CalendarDays, ChartColumn, CircleAlert, CircleCheck, CircleX, Compass, Cpu, FileText, Info, Inbox,
  FlaskConical, LayoutDashboard, MessagesSquare, Plus, Presentation, Settings, SquareKanban, UserRound, Workflow,
} from "lucide-react";
import type { ReactNode } from "react";
import { api } from "@/lib/api";
import { reminders } from "@/lib/domain/kpis";
import { fmtBytes, fmtDate, fmtDateTime } from "@/lib/domain/format";
import { useData, usePolling } from "@/lib/useData";
import { useApp, type Page } from "@/store";
import { useMonitor } from "@/features/discovery/monitor";
import { useAi } from "@/features/ai/store";
import { useWorkflows } from "@/features/workflows/store";
import { useInbox } from "@/features/inbox/sync";
import { Button, Menu, MenuContent, MenuTrigger, Tooltip, cn } from "./ui";
import * as RMenu from "@radix-ui/react-dropdown-menu";
import { t } from "@/lib/i18n";

interface NavItem {
  id: Page;
  label: string;
  icon: ReactNode;
  /** Phase, in der der Bereich umgesetzt wird (nur bei noch nicht verfügbaren Bereichen). */
  phase?: number;
}

export const NAV: NavItem[] = [
  { id: "dashboard", label: "Dashboard", icon: <LayoutDashboard /> },
  { id: "applications", label: "Applications", icon: <SquareKanban /> },
  { id: "discovery", label: "Job Discovery", icon: <Compass /> },
  { id: "profile", label: "My Profile", icon: <UserRound /> },
  { id: "documents", label: "Document Studio", icon: <FileText /> },
  { id: "inbox", label: "Inbox", icon: <Inbox /> },
  { id: "interview", label: "Interview Center", icon: <MessagesSquare /> },
  { id: "calendar", label: "Calendar", icon: <CalendarDays /> },
  { id: "workflows", label: "Workflow Center", icon: <Workflow /> },
  { id: "analytics", label: "Analytics", icon: <ChartColumn /> },
  { id: "portfolio", label: "Portfolio", icon: <Presentation /> },
  { id: "settings", label: "Settings", icon: <Settings /> },
];

/** Schlanke Ansicht: Bewerbungen verfolgen, Unterlagen zur Mappe zusammenfügen, auswerten. */
export const SLIM_PAGES: Page[] = ["dashboard", "applications", "documents", "analytics", "settings"];

export function Sidebar() {
  const page = useApp((s) => s.page);
  const slim = useApp((s) => s.slim);
  const navigate = useApp((s) => s.navigate);
  const newJobs = useMonitor((s) => s.newJobs);
  const searching = useMonitor((s) => s.running);
  const unread = useInbox((s) => s.unread);
  const suggestions = useInbox((s) => s.suggestions);
  const approvals = useWorkflows((s) => s.stats?.approvals ?? 0);
  return (
    <aside className="flex w-[232px] shrink-0 flex-col border-r border-line bg-nav">
      <div className="flex items-center gap-2.5 px-5 pt-5 pb-6">
        <img src="/icon.svg" alt="" className="size-8" />
        <div>
          <div className="text-[1rem] font-semibold tracking-tight">CAREER OS</div>
          <div className="text-[0.714rem] text-subtle">Personal Career Operating System</div>
        </div>
      </div>
      <nav className="flex flex-1 flex-col gap-0.5 overflow-y-auto px-3" aria-label={t("Hauptnavigation")}>
        {NAV.filter((item) => !slim || SLIM_PAGES.includes(item.id)).map((item) => {
          const disabled = item.phase != null;
          const active = page === item.id;
          const btn = (
            <button
              key={item.id}
              type="button"
              disabled={disabled}
              aria-current={active ? "page" : undefined}
              onClick={() => navigate(item.id)}
              className={cn(
                "group flex h-9 w-full items-center gap-3 rounded-[10px] px-3 text-left text-[0.893rem] transition-colors [&_svg]:size-[18px]",
                active ? "bg-primary/14 text-fg font-medium [&_svg]:text-primary" : "text-muted hover:bg-hover hover:text-fg",
                disabled && "cursor-not-allowed opacity-45 hover:bg-transparent hover:text-muted",
              )}
            >
              {item.icon}
              <span className="flex-1 truncate">{slim && item.id === "documents" ? t("Bewerbungsmappen") : item.label}</span>
              {item.id === "discovery" && newJobs > 0 && <span className="rounded-full bg-primary px-1.5 text-[0.643rem] font-semibold text-white" aria-label={t("{n} neue Stellen", { n: newJobs })}>{newJobs > 99 ? "99+" : newJobs}</span>}
              {item.id === "inbox" && (unread > 0 || suggestions > 0) && (
                <span className={cn("rounded-full px-1.5 text-[0.643rem] font-semibold text-white", suggestions > 0 ? "bg-warning" : "bg-primary")} aria-label={t("{u} ungelesen, {s} Vorschläge", { u: unread, s: suggestions })} data-testid="inbox-badge">
                  {Math.min(99, suggestions > 0 ? suggestions : unread)}
                </span>
              )}
              {item.id === "workflows" && approvals > 0 && <span className="rounded-full bg-warning px-1.5 text-[0.643rem] font-semibold text-white" aria-label={t("{n} Freigaben offen", { n: approvals })} data-testid="workflow-badge">{Math.min(99, approvals)}</span>}
              {item.id === "workflows" && searching && <span className="size-2 animate-pulse rounded-full bg-primary" aria-label={t("Suchlauf aktiv")} />}
              {disabled && <span className="rounded bg-hover px-1.5 py-0.5 text-[0.643rem] text-subtle">P{item.phase}</span>}
            </button>
          );
          return disabled ? (
            <Tooltip key={item.id} side="right" content={t("Noch nicht verfügbar – geplant für Phase {p}", { p: item.phase ?? "" })}>
              <span>{btn}</span>
            </Tooltip>
          ) : (
            btn
          );
        })}
      </nav>
      <ResourceMonitor />
    </aside>
  );
}

function Meter({ label, value, max, text }: { label: string; value: number; max: number; text: string }) {
  const ratio = max > 0 ? value / max : 0;
  const color = ratio > 0.9 ? "var(--c-danger)" : ratio > 0.75 ? "var(--c-warning)" : "var(--c-primary)";
  return (
    <div>
      <div className="mb-1 flex justify-between text-[0.714rem]">
        <span className="text-subtle">{label}</span>
        <span className="tabular-nums text-muted">{text}</span>
      </div>
      <div className="h-1 overflow-hidden rounded-full bg-line-strong/60">
        <div className="h-full rounded-full transition-[width] duration-500" style={{ width: `${Math.min(100, ratio * 100)}%`, background: color }} />
      </div>
    </div>
  );
}

/** Ressourcenmonitor (RAM, CPU, App, Datenbank, Speicherplatz) – fragt alle 5 s ab, nur bei sichtbarem Fenster. */
function ResourceMonitor() {
  const stats = usePolling(() => api.systemStats(), 5000);
  if (!stats) return null;
  const preview = api.kind === "preview";
  return (
    <div className="m-3 space-y-2.5 rounded-xl border border-line bg-bg/40 p-3">
      <div className="flex items-center gap-1.5 text-[0.714rem] font-medium tracking-wide text-subtle uppercase">
        <Cpu className="size-3.5" /> {t("Ressourcen")}
      </div>
      {preview ? (
        <p className="text-[0.714rem] text-subtle">{t("Systemwerte nur in der Desktop-App.")}</p>
      ) : (
        <>
          <Meter label="RAM" value={stats.used_memory} max={stats.total_memory} text={`${fmtBytes(stats.used_memory)} / ${fmtBytes(stats.total_memory)}`} />
          <Meter label="CPU" value={stats.cpu_usage} max={100} text={`${Math.round(stats.cpu_usage)} %`} />
          <div className="flex justify-between text-[0.714rem] text-subtle">
            <span>{t("App")} {fmtBytes(stats.app_memory)}</span>
            <span>DB {fmtBytes(stats.db_size)}</span>
          </div>
          {stats.disk_free != null && (
            <div className="text-[0.714rem] text-subtle">{t("Speicher frei:")} {fmtBytes(stats.disk_free)}</div>
          )}
        </>
      )}
    </div>
  );
}

export function Topbar({ title, subtitle, actions }: { title: string; subtitle?: ReactNode; actions?: ReactNode }) {
  const setNew = useApp((s) => s.setNewApplicationOpen);
  return (
    <header className="glass sticky top-0 z-20 flex h-16 shrink-0 items-center gap-4 border-b border-line px-7">
      <div className="min-w-0 flex-1">
        <h1 className="truncate text-[1.286rem] font-semibold">{title}</h1>
        {subtitle && <p className="truncate text-[0.786rem] text-muted">{subtitle}</p>}
      </div>
      {actions}
      <AiStatus />
      <Notifications />
      <Button variant="primary" size="sm" onClick={() => setNew(true)}>
        <Plus className="size-4" /> {t("Bewerbung")}
      </Button>
    </header>
  );
}

function AiStatus() {
  const status = useAi((s) => s.status);
  const refresh = useAi((s) => s.refresh);
  usePolling(refresh, 30000);
  const ok = status?.reachable;
  const busy = status ? status.queue.queued + status.queue.running : 0;
  const navigate = useApp((s) => s.navigate);
  return (
    <Tooltip
      content={
        ok ? (
          <div>
            <div className="font-medium">{t("Ollama verbunden (v{v})", { v: status?.version ?? "?" })}</div>
            <div className="text-muted">{status?.model ? t("Modell: {m} · Modus {o}", { m: status.model, o: status.modes.find((m) => m.key === status.mode)?.label ?? status.mode }) : t("Keine Modelle installiert")}</div>
            {busy > 0 && <div className="text-muted">{t("{n} KI-Auftrag/Aufträge in der Warteschlange", { n: busy })}{status?.paused ? t(" (pausiert)") : ""}</div>}
          </div>
        ) : (
          <div>
            <div className="font-medium">{t("Lokale KI nicht verbunden")}</div>
            <div className="text-muted">{t("Ollama ist optional. Alle Kernfunktionen arbeiten ohne KI.")}</div>
          </div>
        )
      }
    >
      <button type="button" onClick={() => navigate("workflows")} className="flex h-8 items-center gap-2 rounded-full border border-line bg-bg/40 px-3 text-[0.786rem] text-muted hover:border-line-strong">
        <Bot className={cn("size-4", ok ? "text-ai" : "text-subtle", busy > 0 && !status?.paused && "animate-pulse")} />
        <span>{status == null ? t("KI …") : ok ? (busy > 0 ? `${t("KI")} · ${busy}` : t("KI lokal")) : t("KI offline")}</span>
        <span className={cn("size-1.5 rounded-full", ok ? (status?.paused ? "bg-warning" : "bg-success") : "bg-subtle")} />
      </button>
    </Tooltip>
  );
}

const reminderLabel = (k: "task_overdue" | "task_today" | "appointment" | "deadline") => ({
  task_overdue: t("Überfällige Aufgabe"),
  task_today: t("Heute fällig"),
  appointment: t("Termin"),
  deadline: t("Bewerbungsfrist"),
})[k];

function Notifications() {
  const openDetail = useApp((s) => s.openDetail);
  const { data } = useData(async () => {
    const [tasks, appts, apps] = await Promise.all([
      api.list("task", { done: false }),
      api.list("appointment"),
      api.applicationOverview(false),
    ]);
    return reminders(tasks, appts, apps);
  });
  const items = data ?? [];
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button variant="ghost" size="icon" aria-label={`${t("Benachrichtigungen")} (${items.length})`} className="relative">
          <Bell className="size-[18px]" />
          {items.length > 0 && (
            <span className="absolute top-0.5 right-0.5 grid min-w-4 place-items-center rounded-full bg-danger px-1 text-[0.643rem] font-semibold text-white">
              {items.length}
            </span>
          )}
        </Button>
      </MenuTrigger>
      <MenuContent>
        <div className="w-80 p-1">
          <div className="px-2 pt-1 pb-2 text-[0.786rem] font-semibold">{t("Benachrichtigungen")}</div>
          {items.length === 0 && <p className="px-2 pb-2 text-[0.786rem] text-muted">{t("Keine fälligen Aufgaben, Termine oder Fristen.")}</p>}
          {items.map((r, i) => (
            <RMenu.Item
              key={i}
              onSelect={() => r.applicationId != null && openDetail(r.applicationId)}
              className="flex cursor-default gap-2.5 rounded-lg px-2 py-2 outline-none data-[highlighted]:bg-hover"
            >
              <span className={cn("mt-1 size-2 shrink-0 rounded-full", r.kind === "task_overdue" ? "bg-danger" : r.kind === "appointment" ? "bg-ai" : "bg-warning")} />
              <span className="min-w-0">
                <span className="block text-[0.714rem] text-subtle">{reminderLabel(r.kind)} · {r.kind === "appointment" ? fmtDateTime(r.when) : fmtDate(r.when)}</span>
                <span className="block truncate text-[0.857rem]">{r.title}</span>
              </span>
            </RMenu.Item>
          ))}
        </div>
      </MenuContent>
    </Menu>
  );
}

export function Toasts() {
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismissToast);
  return (
    <div className="pointer-events-none fixed bottom-5 left-[252px] z-[60] flex w-96 flex-col gap-2" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} role="status" onClick={() => dismiss(t.id)}
          className="glass pointer-events-auto flex items-start gap-2.5 rounded-xl border border-line-strong px-4 py-3 text-[0.857rem] shadow-2xl animate-fade-in">
          {t.kind === "success" ? <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" /> : t.kind === "error" ? <CircleX className="mt-0.5 size-4 shrink-0 text-danger" /> : <Info className="mt-0.5 size-4 shrink-0 text-primary" />}
          <span className="break-words">{t.message}</span>
        </div>
      ))}
    </div>
  );
}

export function PreviewBanner() {
  if (api.kind !== "preview") return null;
  return (
    <div className="flex items-center gap-2 border-b border-warning/30 bg-warning/10 px-7 py-1.5 text-[0.786rem] text-warning">
      <CircleAlert className="size-3.5" />
      {t("Browser-Vorschau: Daten liegen nur im localStorage dieses Browsers. Die Desktop-App speichert in SQLite.")}
    </div>
  );
}

/** Hinweis im Demo-Modus: fiktive Daten, externe Aktionen gesperrt. */
export function DemoBanner() {
  const demo = useApp((s) => s.demo);
  const navigate = useApp((s) => s.navigate);
  if (!demo) return null;
  return (
    <div className="flex items-center gap-2 border-b border-ai/30 bg-ai/10 px-7 py-1.5 text-[0.786rem] text-ai" data-testid="demo-banner">
      <FlaskConical className="size-3.5" />
      <span className="flex-1">{t("Demo-Modus: fiktive Daten in eigener Datenbank – externe Abrufe, E-Mail-Versand und Kontoverbindungen sind gesperrt. Deine echten Daten bleiben unberührt.")}</span>
      <button type="button" className="underline-offset-2 hover:underline" onClick={() => navigate("portfolio")}>{t("Projektpräsentation")}</button>
      <button type="button" className="underline-offset-2 hover:underline" onClick={() => navigate("settings")}>{t("Demo beenden")}</button>
    </div>
  );
}
