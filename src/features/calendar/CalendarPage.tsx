/** Kalender (I3): Monat/Woche/Tag/Liste mit Terminen, Aufgaben, Fristen und Vorbereitungszeiten. */
import { CalendarDays, ChevronLeft, ChevronRight, Download, Lock, Plus, RefreshCw, Upload } from "lucide-react";
import { useMemo, useState } from "react";
import { api } from "@/lib/api";
import type { CalEvent } from "@/lib/types";
import { fmtTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Button, EmptyState, Spinner, Tabs, cn } from "@/components/ui";
import { AppointmentDialog, emptyAppointment, fromAppointment, type AppointmentDraft } from "./AppointmentDialog";
import { KIND_COLORS, KIND_LABELS, weekdayNames, isoDate, layoutDay, monthGrid, onDay, parseLocal, rangeFor, shift, title, weekDays, type View } from "./cal";
import { locale, t } from "@/lib/i18n";

const HOUR_PX = 44;

export function CalendarPage() {
  const [view, setView] = useState<View>("month");
  const [cursor, setCursor] = useState(() => new Date());
  const [dialog, setDialog] = useState<AppointmentDraft | null>(null);
  const openDetail = useApp((s) => s.openDetail);
  const range = rangeFor(view, cursor);
  const { data: events, loading } = useData(() => api.calendarEvents(range.from, range.to), [range.from, range.to]);
  const google = useData(() => api.googleStatus(), []);
  const connected = !!google.data?.accounts.length;
  const [syncing, setSyncing] = useState(false);

  const open = async (e: CalEvent) => {
    if (e.entry === "deadline" && e.application_id) return openDetail(e.application_id);
    if (e.entry === "task") {
      if (e.application_id) openDetail(e.application_id);
      return;
    }
    if (e.read_only) return;
    const a = await api.get("appointment", e.ref_id).catch(() => null);
    if (a) setDialog(fromAppointment(a));
  };
  const create = (day?: Date, hour?: number) => {
    const d = day ?? cursor;
    const h = hour ?? 9;
    setDialog(emptyAppointment({ starts_at: `${isoDate(d)}T${String(h).padStart(2, "0")}:00` }));
  };
  const syncGoogle = async () => {
    setSyncing(true);
    const r = await mutate(() => api.googleCalendarSync("manual"));
    setSyncing(false);
    if (r) useApp.getState().toast("success", t("Google Kalender: {pushed} hochgeladen, {pulled} übernommen", { pushed: r.pushed, pulled: r.pulled }));
  };
  const exportIcs = async () => {
    const n = await mutate(() => api.calendarExportIcs(null));
    if (n) useApp.getState().toast("success", t("{n} Termine als ICS exportiert", { n }));
  };
  const importIcs = async () => {
    const r = await mutate(() => api.calendarImportIcs());
    if (r) useApp.getState().toast("success", t("ICS-Import: {new} neu, {updated} aktualisiert", { new: r.new, updated: r.updated }));
  };

  return (
    <div className="flex h-full flex-col px-7 py-6" data-testid="calendar-page">
      <div className="mb-4 flex flex-wrap items-end gap-3">
        <div className="mr-auto">
          <h1 className="text-[1.5rem] font-semibold tracking-tight">{t("Kalender")}</h1>
          <p className="text-[0.857rem] text-muted">{connected ? t("Interviews, Fristen, Aufgaben und Vorbereitungszeiten – lokal gespeichert, optional mit Google Kalender abgeglichen.") : t("Interviews, Fristen, Aufgaben und Vorbereitungszeiten – lokal gespeichert.")}</p>
        </div>
        <Button size="sm" onClick={() => void importIcs()}><Upload className="size-4" />{t("ICS importieren")}</Button>
        <Button size="sm" onClick={() => void exportIcs()}><Download className="size-4" />{t("ICS exportieren")}</Button>
        {connected && <Button size="sm" loading={syncing} onClick={() => void syncGoogle()}><RefreshCw className="size-4" />{t("Google abgleichen")}</Button>}
        <Button size="sm" variant="primary" onClick={() => create()}><Plus className="size-4" />{t("Termin")}</Button>
      </div>
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <Tabs value={view} onChange={setView} items={[{ id: "month", label: t("Monat") }, { id: "week", label: t("Woche") }, { id: "day", label: t("Tag") }, { id: "list", label: t("Liste") }]} />
        <div className="ml-2 flex items-center gap-1">
          <Button size="icon" variant="ghost" aria-label={t("Zurück")} onClick={() => setCursor(shift(view, cursor, -1))}><ChevronLeft className="size-4" /></Button>
          <Button size="sm" variant="ghost" onClick={() => setCursor(new Date())}>{t("Heute")}</Button>
          <Button size="icon" variant="ghost" aria-label={t("Weiter")} onClick={() => setCursor(shift(view, cursor, 1))}><ChevronRight className="size-4" /></Button>
        </div>
        <h2 className="text-[1rem] font-medium capitalize" data-testid="calendar-title">{title(view, cursor)}</h2>
        {loading && <Spinner />}
        <Legend />
      </div>
      <div className="min-h-0 flex-1 overflow-hidden rounded-xl border border-line bg-card">
        {view === "month" && <MonthView cursor={cursor} events={events ?? []} onOpen={open} onDay={(d) => { setCursor(d); setView("day"); }} onCreate={create} />}
        {view === "week" && <TimeGrid days={weekDays(cursor)} events={events ?? []} onOpen={open} onCreate={create} />}
        {view === "day" && <TimeGrid days={[cursor]} events={events ?? []} onOpen={open} onCreate={create} />}
        {view === "list" && <ListView events={events ?? []} onOpen={open} />}
      </div>
      {dialog && <AppointmentDialog open initial={dialog} onClose={() => setDialog(null)} />}
    </div>
  );
}

function Legend() {
  return (
    <div className="ml-auto flex flex-wrap gap-3 text-[0.714rem] text-muted">
      {["interview", "deadline", "preparation", "task", "other"].map((k) => (
        <span key={k} className="flex items-center gap-1"><span className="size-2 rounded-full" style={{ background: KIND_COLORS[k] }} />{KIND_LABELS[k]}</span>
      ))}
      <span className="flex items-center gap-1"><Lock className="size-3" />{t("Google (nur lesen)")}</span>
    </div>
  );
}

function Chip({ e, onOpen, compact }: { e: CalEvent; onOpen: (e: CalEvent) => void; compact?: boolean }) {
  const color = KIND_COLORS[e.kind] ?? KIND_COLORS.other;
  return (
    <button type="button" onClick={(ev) => { ev.stopPropagation(); onOpen(e); }} title={e.title}
      className={cn("flex w-full items-center gap-1 truncate rounded px-1.5 text-left text-[0.714rem] hover:brightness-125", compact ? "py-0" : "py-0.5", e.done && "line-through opacity-60")}
      style={{ background: `color-mix(in srgb, ${color} 20%, transparent)`, color }}>
      {e.read_only && e.source === "google" && <Lock className="size-2.5 shrink-0" />}
      {!e.all_day && <span className="tabular-nums opacity-80">{fmtTime(e.start)}</span>}
      <span className="truncate">{e.title}</span>
    </button>
  );
}

function MonthView({ cursor, events, onOpen, onDay: openDay, onCreate }: { cursor: Date; events: CalEvent[]; onOpen: (e: CalEvent) => void; onDay: (d: Date) => void; onCreate: (d: Date) => void }) {
  const days = monthGrid(cursor);
  const today = isoDate(new Date());
  return (
    <div className="grid h-full grid-rows-[auto_1fr]">
      <div className="grid grid-cols-7 border-b border-line text-center text-[0.714rem] text-subtle">{weekdayNames().map((w) => <div key={w} className="py-1.5">{w}</div>)}</div>
      <div className="grid grid-cols-7 grid-rows-6">
        {days.map((d) => {
          const list = onDay(events, d);
          const iso = isoDate(d);
          return (
            <div key={iso} role="gridcell" aria-label={d.toLocaleDateString(locale())} onDoubleClick={() => onCreate(d)}
              className={cn("min-h-0 overflow-hidden border-r border-b border-line p-1", d.getMonth() !== cursor.getMonth() && "bg-bg/30 text-subtle")}>
              <button type="button" onClick={() => openDay(d)} className={cn("mb-0.5 rounded px-1 text-[0.75rem] hover:bg-hover", iso === today && "bg-primary font-semibold text-white")}>{d.getDate()}</button>
              <div className="space-y-0.5">
                {list.slice(0, 3).map((e) => <Chip key={e.key} e={e} onOpen={onOpen} compact />)}
                {list.length > 3 && <button type="button" onClick={() => openDay(d)} className="px-1 text-[0.643rem] text-muted hover:text-fg">{t("+{n} weitere", { n: list.length - 3 })}</button>}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function TimeGrid({ days, events, onOpen, onCreate }: { days: Date[]; events: CalEvent[]; onOpen: (e: CalEvent) => void; onCreate: (d: Date, h: number) => void }) {
  const today = isoDate(new Date());
  const hours = Array.from({ length: 24 }, (_, i) => i);
  const layouts = useMemo(() => days.map((d) => layoutDay(events, d)), [days, events]);
  return (
    <div className="flex h-full flex-col">
      <div className="grid border-b border-line" style={{ gridTemplateColumns: `52px repeat(${days.length}, 1fr)` }}>
        <div />
        {days.map((d) => (
          <div key={isoDate(d)} className="border-l border-line px-1.5 py-1">
            <div className={cn("text-[0.75rem]", isoDate(d) === today ? "font-semibold text-primary" : "text-muted")}>{d.toLocaleDateString(locale(), { weekday: "short", day: "2-digit", month: "2-digit" })}</div>
            <div className="space-y-0.5">{onDay(events, d).filter((e) => e.all_day).map((e) => <Chip key={e.key} e={e} onOpen={onOpen} compact />)}</div>
          </div>
        ))}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto" ref={(el) => { if (el && !el.dataset.scrolled) { el.scrollTop = 7 * HOUR_PX; el.dataset.scrolled = "1"; } }}>
        <div className="relative grid" style={{ gridTemplateColumns: `52px repeat(${days.length}, 1fr)`, height: 24 * HOUR_PX }}>
          <div>{hours.map((h) => <div key={h} className="pr-1.5 text-right text-[0.643rem] text-subtle" style={{ height: HOUR_PX }}>{String(h).padStart(2, "0")}:00</div>)}</div>
          {days.map((d, di) => (
            <div key={isoDate(d)} className="relative border-l border-line">
              {hours.map((h) => <div key={h} className="border-b border-line/60 hover:bg-hover/40" style={{ height: HOUR_PX }} onDoubleClick={() => onCreate(d, h)} />)}
              {layouts[di].map((p) => {
                const color = KIND_COLORS[p.event.kind] ?? KIND_COLORS.other;
                const w = 100 / p.lanes;
                return (
                  <div key={p.event.key} className="absolute" style={{ top: ((p.top - p.prep) / 60) * HOUR_PX, left: `calc(${p.lane * w}% + 2px)`, width: `calc(${w}% - 4px)` }}>
                    {p.prep > 0 && (
                      <div title={t("Vorbereitung {n} Min.", { n: p.prep })} className="rounded-t border border-dashed" style={{ height: (p.prep / 60) * HOUR_PX, borderColor: color, background: `repeating-linear-gradient(45deg, transparent 0 4px, color-mix(in srgb, ${color} 15%, transparent) 4px 8px)` }} />
                    )}
                    <button type="button" onClick={() => onOpen(p.event)} data-testid="time-event"
                      className={cn("block w-full overflow-hidden rounded px-1.5 py-0.5 text-left text-[0.714rem] hover:brightness-125", p.prep > 0 && "rounded-t-none")}
                      style={{ height: (p.height / 60) * HOUR_PX - 2, background: `color-mix(in srgb, ${color} 24%, var(--c-card))`, borderLeft: `3px solid ${color}` }}>
                      <div className="flex items-center gap-1 font-medium">{p.event.read_only && <Lock className="size-2.5" />}<span className="truncate">{p.event.title}</span></div>
                      <div className="truncate text-muted">{fmtTime(p.event.start)}{p.event.end ? `–${fmtTime(p.event.end)}` : ""}{p.event.location ? ` · ${p.event.location}` : ""}</div>
                    </button>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function ListView({ events, onOpen }: { events: CalEvent[]; onOpen: (e: CalEvent) => void }) {
  const groups = useMemo(() => {
    const m = new Map<string, CalEvent[]>();
    for (const e of events) {
      const k = e.start.slice(0, 10);
      m.set(k, [...(m.get(k) ?? []), e]);
    }
    return [...m.entries()];
  }, [events]);
  if (!events.length) return <div className="p-8"><EmptyState icon={<CalendarDays className="size-5" />} title={t("Keine Einträge in den nächsten 60 Tagen")} /></div>;
  return (
    <div className="h-full overflow-y-auto p-4">
      {groups.map(([day, list]) => (
        <section key={day} className="mb-4">
          <h3 className="mb-1 text-[0.786rem] font-medium text-muted">{parseLocal(day).toLocaleDateString(locale(), { weekday: "long", day: "2-digit", month: "long" })}</h3>
          <div className="divide-y divide-line rounded-lg border border-line">
            {list.map((e) => (
              <button key={e.key} type="button" onClick={() => onOpen(e)} className="flex w-full items-center gap-3 px-3 py-2 text-left text-[0.857rem] hover:bg-hover">
                <span className="size-2 shrink-0 rounded-full" style={{ background: KIND_COLORS[e.kind] ?? KIND_COLORS.other }} />
                <span className="w-24 shrink-0 tabular-nums text-muted">{e.all_day ? t("ganztägig") : `${fmtTime(e.start)}${e.end ? `–${fmtTime(e.end)}` : ""}`}</span>
                <span className={cn("flex-1 truncate", e.done && "line-through text-subtle")}>{e.title}</span>
                {e.prep_minutes ? <span className="text-[0.714rem] text-subtle">{t("+{n} Min. Vorbereitung", { n: e.prep_minutes })}</span> : null}
                <span className="text-[0.714rem] text-subtle">{KIND_LABELS[e.kind] ?? e.kind}{e.read_only && e.source === "google" ? " · Google" : ""}</span>
              </button>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}


