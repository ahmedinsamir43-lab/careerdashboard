/** Schnellbearbeitung: viele Bewerbungen zügig durchgehen – Status per Klick oder Taste
 *  (O offen, T Telefonat, G Gespräch, A Absage), Mehrfachauswahl und Rückgängig. */
import { CalendarDays, CheckSquare, Keyboard, Undo2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ApplicationOverview, Status } from "@/lib/types";
import { api } from "@/lib/api";
import { statusMeta } from "@/lib/domain/status";
import { fmtDate, todayIso } from "@/lib/domain/format";
import { mutate, useApp } from "@/store";
import { Button, EmptyState, Input, Select, cn } from "@/components/ui";
import { t } from "@/lib/i18n";

/** Schnellstatus mit Taste */
export const QUICK: { status: Status; key: string; label: () => string }[] = [
  { status: "applied", key: "o", label: () => t("Offen") },
  { status: "screening", key: "t", label: () => t("Telefonat") },
  { status: "interview", key: "g", label: () => t("Gespräch") },
  { status: "second_interview", key: "2", label: () => t("2. Gespräch") },
  { status: "rejected", key: "a", label: () => t("Absage") },
];

const OPEN: Status[] = ["draft", "applied", "screening", "interview", "second_interview", "offer"];

type Scope = "open" | "waiting" | "rejected" | "all";

export function weeksSince(d: string | null, now = Date.now()): number | null {
  if (!d) return null;
  const ms = now - new Date(`${d.slice(0, 10)}T00:00:00`).getTime();
  return Number.isFinite(ms) ? Math.max(0, Math.floor(ms / (7 * 86_400_000))) : null;
}

/** Sichtbare Zeilen: Umfang + Mindestalter, älteste Bewerbung zuerst. */
export function quickRows(apps: ApplicationOverview[], scope: Scope, minWeeks: number, now = Date.now()): ApplicationOverview[] {
  return apps
    .filter((a) => (scope === "all" ? true : scope === "waiting" ? a.status === "applied" : scope === "rejected" ? a.status === "rejected" : OPEN.includes(a.status)))
    .filter((a) => !minWeeks || (weeksSince(a.applied_on, now) ?? 0) >= minWeeks)
    .sort((a, b) => (a.applied_on ?? "9999").localeCompare(b.applied_on ?? "9999") || a.id - b.id);
}

export function QuickView({ apps }: { apps: ApplicationOverview[] }) {
  const openDetail = useApp((s) => s.openDetail);
  const toast = useApp((s) => s.toast);
  const [scope, setScope] = useState<Scope>("open");
  const [minWeeks, setMinWeeks] = useState(0);
  const [cursor, setCursor] = useState(0);
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [undo, setUndo] = useState<{ ids: number[]; label: string }[]>([]);
  // Datum des Ereignisses (Telefonat, Einladung, Absage …); heute = jetziger Zeitpunkt
  const today = todayIso();
  const [day, setDay] = useState(today);
  const backdated = day !== today;
  const box = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => quickRows(apps, scope, minWeeks), [apps, scope, minWeeks]);
  const cur = rows[Math.min(cursor, rows.length - 1)];

  useEffect(() => {
    if (cursor >= rows.length && rows.length) setCursor(rows.length - 1);
  }, [rows.length, cursor]);
  useEffect(() => {
    box.current?.querySelector(`[data-row="${cur?.id}"]`)?.scrollIntoView({ block: "nearest" });
  }, [cur?.id]);
  useEffect(() => box.current?.focus(), []);

  const setStatus = async (ids: number[], status: Status) => {
    if (!ids.length) return;
    const r = await mutate(() => api.applicationsMoveMany(ids, status, t("Schnellbearbeitung"), backdated ? day : undefined));
    if (!r) return;
    const label = t("{n} → {s}", { n: ids.length, s: QUICK.find((q) => q.status === status)?.label() ?? statusMeta(status).label }) + (backdated ? ` (${fmtDate(day)})` : "");
    if (r.length) setUndo((u) => [...u.slice(-19), { ids: r, label }]);
    if (ids.length > 1) {
      toast("success", label);
      setSel(new Set());
    } else if (cur && ids[0] === cur.id) {
      // Zeile bleibt sichtbar → zur nächsten springen; verschwindet sie, rückt die nächste nach
      const stays = quickRows([{ ...cur, status }], scope, minWeeks).length > 0;
      if (stays) setCursor((c) => Math.min(c + 1, rows.length - 1));
    }
  };

  /** Absage nach Gespräch: Gespräch vor der Absage nachtragen (Datum aus dem Feld, sonst „Datum unbekannt“) */
  const rejectAfterInterview = async (ids: number[], stage: "interview" | "second_interview" = "interview") => {
    if (!ids.length) return;
    const r = await mutate(() => api.applicationsRejectAfterInterview(ids, stage, backdated ? day : undefined));
    if (!r) return;
    const label = (stage === "interview" ? t("{n} → Absage nach Gespräch", { n: ids.length }) : t("{n} → Absage nach 2. Gespräch", { n: ids.length }))
      + (backdated ? ` (${t("Gespräch am {d}", { d: fmtDate(day) })})` : "");
    if (r.length) setUndo((u) => [...u.slice(-19), { ids: r, label }]);
    else toast("success", t("Bereits mit Gespräch erfasst"));
    if (ids.length > 1) {
      toast("success", label);
      setSel(new Set());
    } else if (cur && ids[0] === cur.id) {
      const stays = quickRows([{ ...cur, status: "rejected" }], scope, minWeeks).length > 0;
      if (stays) setCursor((c) => Math.min(c + 1, rows.length - 1));
    }
  };

  const undoLast = async () => {
    const last = undo[undo.length - 1];
    if (!last) return;
    const n = await mutate(() => api.applicationsUndoMoves(last.ids));
    setUndo((u) => u.slice(0, -1));
    if (n !== undefined) toast(n ? "success" : "error", n ? t("Rückgängig: {l}", { l: last.label }) : t("Nicht mehr rückgängig zu machen (inzwischen geändert)"));
  };

  const targets = () => (sel.size ? [...sel] : cur ? [cur.id] : []);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return;
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && k === "z") {
      e.preventDefault();
      void undoLast();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (k === "arrowdown" || k === "j") setCursor((c) => Math.min(c + 1, rows.length - 1));
    else if (k === "arrowup" || k === "k") setCursor((c) => Math.max(c - 1, 0));
    else if (k === " " && cur) {
      const n = new Set(sel);
      if (n.has(cur.id)) n.delete(cur.id); else n.add(cur.id);
      setSel(n);
      setCursor((c) => Math.min(c + 1, rows.length - 1));
    } else if (k === "enter" && cur) openDetail(cur.id);
    else if (k === "escape") setSel(new Set());
    else if (k === "n") void rejectAfterInterview(targets());
    else if (k === "m") void rejectAfterInterview(targets(), "second_interview");
    else {
      const q = QUICK.find((x) => x.key === k);
      if (!q) return;
      void setStatus(targets(), q.status);
    }
    e.preventDefault();
  };

  return (
    <div className="flex h-full flex-col px-7 pb-4">
      <div className="flex flex-wrap items-center gap-2 pb-2.5">
        <Select value={scope} onChange={(e) => { setScope(e.target.value as Scope); setCursor(0); }} className="h-8 w-56 text-[0.857rem]" aria-label={t("Umfang")}>
          <option value="open">{t("Laufende Bewerbungen")}</option>
          <option value="waiting">{t("Nur „Beworben“ (ohne Rückmeldung)")}</option>
          <option value="rejected">{t("Nur Absagen")}</option>
          <option value="all">{t("Alle")}</option>
        </Select>
        <Select value={minWeeks} onChange={(e) => { setMinWeeks(Number(e.target.value)); setCursor(0); }} className="h-8 w-48 text-[0.857rem]" aria-label={t("Mindestalter")}>
          <option value={0}>{t("jedes Alter")}</option>
          {[2, 4, 6, 8, 12].map((w) => <option key={w} value={w}>{t("älter als {n} Wochen", { n: w })}</option>)}
        </Select>
        <label className={cn("flex h-8 items-center gap-1.5 rounded-lg border px-2 text-[0.786rem]", backdated ? "border-warning text-warning" : "border-line text-muted")}
          title={t("Datum, mit dem Statuswechsel gespeichert werden – z. B. Tag der Einladung oder Absage")}>
          <CalendarDays className="size-3.5" />{t("Datum")}
          <Input type="date" value={day} max={today} onChange={(e) => setDay(e.target.value || today)} className="h-6 w-[8.5rem] border-0 bg-transparent px-1 text-[0.786rem]" aria-label={t("Datum des Statuswechsels")} data-testid="quick-date" />
          {backdated && <button type="button" className="text-primary hover:underline" onClick={() => setDay(today)}>{t("heute")}</button>}
        </label>
        <span className="text-[0.786rem] text-muted">{t("{n} Bewerbungen", { n: rows.length })}</span>
        <span className="flex-1" />
        <Button size="sm" variant="ghost" onClick={() => setSel(sel.size === rows.length ? new Set() : new Set(rows.map((r) => r.id)))}><CheckSquare className="size-3.5" />{sel.size === rows.length && rows.length ? t("Auswahl aufheben") : t("Alle auswählen")}</Button>
        <Button size="sm" onClick={() => void undoLast()} disabled={!undo.length} title={undo.length ? undo[undo.length - 1].label : undefined} data-testid="quick-undo"><Undo2 className="size-3.5" />{t("Rückgängig")}</Button>
      </div>
      {sel.size > 0 && (
        <div className="mb-2 flex flex-wrap items-center gap-2 rounded-xl border border-primary/40 bg-primary/5 px-3 py-2 text-[0.857rem]" data-testid="quick-bulk">
          <b>{t("{n} ausgewählt", { n: sel.size })}</b>
          {QUICK.map((q) => <Button key={q.status} size="sm" onClick={() => void setStatus([...sel], q.status)}>{t("→ {s}", { s: q.label() })}</Button>)}
          <Button size="sm" onClick={() => void rejectAfterInterview([...sel])}>{t("→ Absage nach Gespräch")}</Button>
          <Button size="sm" onClick={() => void rejectAfterInterview([...sel], "second_interview")}>{t("→ Absage nach 2. Gespräch")}</Button>
          <Button size="sm" variant="ghost" onClick={() => setSel(new Set())}>{t("Auswahl aufheben")}</Button>
        </div>
      )}
      <div ref={box} tabIndex={0} onKeyDown={onKey} className="min-h-0 flex-1 overflow-auto rounded-xl border border-line outline-none focus-visible:ring-2 focus-visible:ring-primary/40" data-testid="quick-view" aria-label={t("Schnellbearbeitung")}>
        {!rows.length ? <EmptyState title={t("Nichts zu tun")}>{t("Keine Bewerbungen für diese Auswahl.")}</EmptyState> : (
          <table className="w-full border-separate border-spacing-0 text-[0.857rem]">
            <thead className="sticky top-0 z-10 bg-bg text-left text-[0.75rem] text-subtle">
              <tr>{["", t("Stelle / Unternehmen"), t("Beworben"), t("Status setzen")].map((h, i) => <th key={i} className="border-b border-line px-3 py-2 font-medium">{h}</th>)}</tr>
            </thead>
            <tbody>
              {rows.map((a, i) => {
                const w = weeksSince(a.applied_on);
                const active = cur?.id === a.id;
                return (
                  <tr key={a.id} data-row={a.id} onClick={() => setCursor(i)} className={cn("cursor-default", active ? "bg-primary/10" : "hover:bg-hover")}>
                    <td className="w-8 border-b border-line px-3 py-2">
                      <input type="checkbox" className="accent-[var(--c-primary)]" checked={sel.has(a.id)} aria-label={t("Auswählen")}
                        onChange={(e) => { const n = new Set(sel); if (e.target.checked) n.add(a.id); else n.delete(a.id); setSel(n); }} />
                    </td>
                    <td className="border-b border-line px-3 py-2">
                      <button type="button" className="text-left font-medium hover:underline" onClick={() => openDetail(a.id)}>{a.position}</button>
                      <div className="text-[0.75rem] text-muted">{a.company_name}{a.location && ` · ${a.location}`}</div>
                    </td>
                    <td className="border-b border-line px-3 py-2 text-muted tabular-nums whitespace-nowrap">
                      {fmtDate(a.applied_on)}
                      {w != null && <div className={cn("text-[0.714rem]", w >= 6 ? "text-warning" : "text-subtle")}>{t("vor {n} Wo.", { n: w })}</div>}
                    </td>
                    <td className="border-b border-line px-3 py-2">
                      <div className="flex flex-wrap gap-1">
                        {QUICK.map((q) => {
                          const on = a.status === q.status;
                          const m = statusMeta(q.status);
                          return (
                            <button key={q.status} type="button" onClick={(e) => { e.stopPropagation(); setCursor(i); void setStatus([a.id], q.status); }}
                              className={cn("rounded-md border px-2 py-0.5 text-[0.75rem]", on ? "border-transparent font-medium" : "border-line text-muted hover:border-line-strong")}
                              style={on ? { background: `color-mix(in srgb, ${m.color} 22%, transparent)`, color: m.color } : undefined}
                              title={t("Taste {k}", { k: q.key.toUpperCase() })}>
                              {q.label()}
                            </button>
                          );
                        })}
                        {(["interview", "second_interview"] as const).map((stage) => {
                          const first = stage === "interview";
                          const on = a.status === "rejected" && (first ? a.reached_interview && !a.reached_second_interview : a.reached_second_interview);
                          const m = statusMeta(stage);
                          return (
                            <button key={stage} type="button" onClick={(e) => { e.stopPropagation(); setCursor(i); if (!on) void rejectAfterInterview([a.id], stage); }}
                              className={cn("rounded-md border px-2 py-0.5 text-[0.75rem]", on ? "border-transparent font-medium" : "border-line text-muted hover:border-line-strong")}
                              style={on ? { background: `color-mix(in srgb, ${m.color} 22%, transparent)`, color: m.color } : undefined}
                              title={first
                                ? (on ? t("Absage nach Gespräch erfasst") : t("Absage nach Gespräch – Gespräch wird vor der Absage nachgetragen (Taste N)"))
                                : (on ? t("Absage nach 2. Gespräch erfasst") : t("Absage nach 2. Gespräch – fehlende Gespräche werden vor der Absage nachgetragen (Taste M)"))}
                              data-testid={first ? "quick-after-iv" : "quick-after-iv2"}>
                              {first ? t("nach Gespräch") : t("nach 2. Gespräch")}
                            </button>
                          );
                        })}
                        {!QUICK.some((q) => q.status === a.status) && <span className="px-1 text-[0.75rem]" style={{ color: statusMeta(a.status).color }}>{statusMeta(a.status).label}</span>}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      <p className="flex items-center gap-1.5 pt-2 text-[0.714rem] text-subtle"><Keyboard className="size-3.5" />{t("Tasten: ↑/↓ wechseln · O offen · T Telefonat · G Gespräch · 2 2. Gespräch · A Absage · N Absage nach Gespräch · M Absage nach 2. Gespräch · Leertaste auswählen · Enter öffnen · Strg+Z rückgängig. Mit Auswahl wirken die Tasten auf alle markierten. Ein anderes Datum (oben) gilt für alle folgenden Wechsel.")}</p>
    </div>
  );
}
