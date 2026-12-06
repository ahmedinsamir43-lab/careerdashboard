/** Monatsverlauf: verschickte Bewerbungen, daraus Einladungen und Absagen (gruppierte Balken je Monat des Versands).
 *  Darunter ein Zeitraum-Regler (zwei Griffe, verschiebbares Fenster) über alle Monate. */
import { useEffect, useMemo, useRef, useState } from "react";
import type { AnReport } from "@/lib/types";
import { TIMELINE_COLORS } from "@/lib/domain/status";
import { locale, t } from "@/lib/i18n";

type Month = AnReport["timeline"][number];
const SERIES = [
  { key: "sent", label: () => t("Verschickt") },
  { key: "invited", label: () => t("Einladung erhalten") },
  { key: "rejected", label: () => t("Absage") },
] as const;

export function monthLabel(m: string, long = false) {
  const [y, mo] = m.split("-").map(Number);
  return new Intl.DateTimeFormat(locale(), { month: long ? "long" : "short", year: long ? "numeric" : "2-digit" }).format(new Date(y, mo - 1, 1));
}

/** Achsenteilung: „schöne“ Obergrenze und Schritte */
export function ticks(max: number): number[] {
  if (max <= 0) return [0];
  const raw = max / 4;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw;
  const top = Math.ceil(max / step) * step;
  return Array.from({ length: Math.round(top / step) + 1 }, (_, i) => i * step);
}

/** Lückenlose Monatsreihe vom ersten bis zum letzten Monat (fehlende Monate mit 0). */
export function fillMonths(data: Month[]): Month[] {
  if (!data.length) return [];
  const by = new Map(data.map((d) => [d.month, d]));
  const out: Month[] = [];
  let [y, m] = data[0].month.split("-").map(Number);
  const last = data[data.length - 1].month;
  for (let guard = 0; guard < 600; guard++) {
    const key = `${y}-${String(m).padStart(2, "0")}`;
    out.push(by.get(key) ?? { month: key, sent: 0, invited: 0, rejected: 0, open: 0 });
    if (key >= last) break;
    m += 1;
    if (m > 12) { m = 1; y += 1; }
  }
  return out;
}

/** Ausschnitt [a, b] (Indizes) zum Zeitraum der Seite; ohne Grenze = erster bzw. letzter Monat. */
export function windowFromRange(months: string[], from: string | null, to: string | null): [number, number] {
  const n = months.length;
  if (!n) return [0, 0];
  const fm = from?.slice(0, 7), tm = to?.slice(0, 7);
  let a = fm ? months.findIndex((m) => m >= fm) : 0;
  let b = tm ? n - 1 - [...months].reverse().findIndex((m) => m <= tm) : n - 1;
  if (a < 0) a = n - 1;
  if (b > n - 1) b = -1;
  if (b < a) b = a;
  return [Math.max(0, a), Math.max(0, b)];
}

/** Zeitraum (erster bis letzter Tag) zum Ausschnitt; ganzer Verlauf = kein Filter. */
export function rangeFromWindow(months: string[], a: number, b: number): { from: string | null; to: string | null } {
  if (a <= 0 && b >= months.length - 1) return { from: null, to: null };
  const [y, m] = months[b].split("-").map(Number);
  const lastDay = new Date(y, m, 0).getDate();
  return { from: `${months[a]}-01`, to: `${months[b]}-${String(lastDay).padStart(2, "0")}` };
}

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(720);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setW(Math.max(280, Math.floor(e.contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

type Range = { from: string | null; to: string | null };

export function Timeline({ data, range, onRange }: { data: Month[]; range: Range; onRange: (r: Range) => void }) {
  const all = useMemo(() => fillMonths(data), [data]);
  const keys = useMemo(() => all.map((d) => d.month), [all]);
  const [hover, setHover] = useState<number | null>(null);
  const [box, width] = useWidth<HTMLDivElement>();
  const committed = useMemo(() => windowFromRange(keys, range.from, range.to), [keys, range.from, range.to]);
  const [win, setWin] = useState<[number, number]>(committed);
  const drag = useRef<{ kind: "a" | "b" | "move"; x0: number; w0: [number, number] } | null>(null);
  useEffect(() => { if (!drag.current) setWin(committed); }, [committed]);

  if (!all.length) return <p className="px-5 pb-4 text-[0.857rem] text-muted">{t("Noch keine versendeten Bewerbungen im Zeitraum.")}</p>;
  const [a, b] = win;
  const shown = all.slice(a, b + 1);
  const ys = ticks(Math.max(...shown.map((d) => d.sent)));
  const top = ys[ys.length - 1] || 1;
  const H = 180, padL = 30, padB = 22;
  const groupW = (width - padL - 8) / shown.length;
  const barW = Math.max(3, Math.min(22, (groupW - 10) / 3 - 2));
  const W = width;
  const y = (v: number) => 8 + (H - 8) * (1 - v / top);
  const h = hover != null ? shown[hover] : null;

  // Regler: ganze Breite für alle Monate
  const BH = 40, cell = (W - padL - 8) / all.length;
  const bx = (i: number) => padL + i * cell;
  const maxSent = Math.max(1, ...all.map((d) => d.sent));
  const commit = (w: [number, number]) => {
    const r = rangeFromWindow(keys, w[0], w[1]);
    if (r.from !== range.from || r.to !== range.to) onRange(r);
  };
  const onDown = (kind: "a" | "b" | "move") => (e: React.PointerEvent) => {
    e.preventDefault();
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    drag.current = { kind, x0: e.clientX, w0: win };
  };
  const onMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const steps = Math.round((e.clientX - d.x0) / cell);
    const [a0, b0] = d.w0;
    const n = all.length - 1;
    let next: [number, number];
    if (d.kind === "a") next = [Math.min(Math.max(0, a0 + steps), b0), b0];
    else if (d.kind === "b") next = [a0, Math.max(Math.min(n, b0 + steps), a0)];
    else {
      const s = Math.max(-a0, Math.min(n - b0, steps));
      next = [a0 + s, b0 + s];
    }
    if (next[0] !== win[0] || next[1] !== win[1]) setWin(next);
  };
  const onUp = () => {
    if (!drag.current) return;
    drag.current = null;
    commit(win);
  };
  const key = (which: "a" | "b") => (e: React.KeyboardEvent) => {
    const d = e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1 : e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = all.length - 1;
    const next: [number, number] = which === "a" ? [Math.min(Math.max(0, a + d), b), b] : [a, Math.max(Math.min(n, b + d), a)];
    setWin(next);
    commit(next);
  };
  const limited = a > 0 || b < all.length - 1;
  // Beschriftung im Regler: höchstens ~8 Monatsnamen
  const every = Math.max(1, Math.ceil(all.length / 8));

  return (
    <div className="px-5 pb-4" ref={box}>
      <div className="mb-2 flex flex-wrap gap-4 text-[0.75rem] text-muted" aria-hidden>
        {SERIES.map((s) => <span key={s.key} className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-3 rounded-[2px]" style={{ background: TIMELINE_COLORS[s.key] }} />{s.label()}</span>)}
      </div>
      <div className="relative">
        <svg width={W} height={H + padB} role="img" aria-label={t("Bewerbungen je Monat")} className="block text-subtle" onMouseLeave={() => setHover(null)}>
          {ys.map((v) => (
            <g key={v}>
              <line x1={padL} x2={W} y1={y(v)} y2={y(v)} stroke="currentColor" strokeOpacity={v === 0 ? 0.5 : 0.15} />
              <text x={padL - 6} y={y(v) + 3} textAnchor="end" fontSize={10} fill="currentColor">{v}</text>
            </g>
          ))}
          {shown.map((d, i) => {
            const x0 = padL + i * groupW + (groupW - (barW + 2) * 3 + 2) / 2;
            const r = Math.min(3, barW / 2);
            return (
              <g key={d.month} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)} onBlur={() => setHover(null)} tabIndex={0} className="outline-none"
                aria-label={`${monthLabel(d.month, true)}: ${SERIES.map((s) => `${s.label()} ${d[s.key]}`).join(", ")}`}>
                <rect x={padL + i * groupW} y={0} width={groupW} height={H} fill="currentColor" fillOpacity={hover === i ? 0.06 : 0} />
                {SERIES.map((s, j) => {
                  const v = d[s.key];
                  const tp = y(v), hh = H - tp;
                  return v > 0 ? (
                    <path key={s.key} fill={TIMELINE_COLORS[s.key]}
                      d={`M${x0 + j * (barW + 2)},${H} V${tp + Math.min(r, hh)} q0,-${r} ${r},-${r} h${barW - 2 * r} q${r},0 ${r},${r} V${H} Z`} />
                  ) : null;
                })}
                {(shown.length <= 14 || i % Math.ceil(shown.length / 14) === 0) && (
                  <text x={padL + i * groupW + groupW / 2} y={H + 15} textAnchor="middle" fontSize={10} fill="currentColor">{monthLabel(d.month)}</text>
                )}
              </g>
            );
          })}
        </svg>
        {h && (
          <div className="pointer-events-none absolute top-1 rounded-lg border border-line bg-elevated px-2.5 py-1.5 text-[0.75rem] shadow-lg"
            style={{ left: Math.min(padL + (hover! + 1) * groupW + 4, Math.max(0, W - 170)) }}>
            <div className="mb-1 font-medium">{monthLabel(h.month, true)}</div>
            {SERIES.map((s) => (
              <div key={s.key} className="flex items-center gap-2">
                <span className="inline-block h-0.5 w-3" style={{ background: TIMELINE_COLORS[s.key] }} />
                <b className="tabular-nums">{h[s.key]}</b><span className="text-muted">{s.label()}</span>
              </div>
            ))}
            <div className="mt-0.5 text-subtle">{t("{n} noch offen", { n: h.open })}</div>
          </div>
        )}
      </div>

      {all.length > 1 && (
        <div className="mt-2" data-testid="an-brush">
          <div className="mb-1 flex items-center gap-2 text-[0.75rem] text-muted">
            <span>{t("Zeitraum")}: <b className="text-fg">{monthLabel(all[a].month, true)} – {monthLabel(all[b].month, true)}</b></span>
            <span className="text-subtle">{t("(Griffe ziehen oder Fenster verschieben – gilt für die ganze Seite)")}</span>
            {limited && <button type="button" className="ml-auto text-primary hover:underline" onClick={() => { setWin([0, all.length - 1]); onRange({ from: null, to: null }); }} data-testid="an-brush-reset">{t("Ganzer Verlauf")}</button>}
          </div>
          <svg width={W} height={BH + 16} className="block touch-none select-none text-subtle" onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp}>
            {all.map((d, i) => {
              const hh = (d.sent / maxSent) * (BH - 8);
              return <rect key={d.month} x={bx(i) + cell * 0.15} y={BH - hh} width={Math.max(1, cell * 0.7)} height={hh} rx={1} fill={TIMELINE_COLORS.sent} fillOpacity={i >= a && i <= b ? 0.75 : 0.25} />;
            })}
            <line x1={padL} x2={W - 8} y1={BH} y2={BH} stroke="currentColor" strokeOpacity={0.4} />
            {all.map((d, i) => (i % every === 0 ? <text key={d.month} x={bx(i) + cell / 2} y={BH + 12} textAnchor="middle" fontSize={9} fill="currentColor">{monthLabel(d.month)}</text> : null))}
            {/* abgedunkelte Bereiche außerhalb */}
            <rect x={padL} y={0} width={bx(a) - padL} height={BH} fill="var(--c-bg)" fillOpacity={0.55} pointerEvents="none" />
            <rect x={bx(b + 1)} y={0} width={Math.max(0, W - 8 - bx(b + 1))} height={BH} fill="var(--c-bg)" fillOpacity={0.55} pointerEvents="none" />
            {/* Fenster */}
            <rect x={bx(a)} y={0.5} width={bx(b + 1) - bx(a)} height={BH - 1} rx={4} fill="var(--c-primary)" fillOpacity={0.08} stroke="var(--c-primary)" strokeOpacity={0.7}
              className="cursor-grab active:cursor-grabbing" onPointerDown={onDown("move")} data-testid="an-brush-window" />
            {(["a", "b"] as const).map((which) => {
              const x = which === "a" ? bx(a) : bx(b + 1);
              const idx = which === "a" ? a : b;
              return (
                <g key={which} className="cursor-ew-resize outline-none" onPointerDown={onDown(which)} onKeyDown={key(which)} tabIndex={0} role="slider"
                  aria-label={which === "a" ? t("Beginn des Zeitraums") : t("Ende des Zeitraums")} aria-valuemin={0} aria-valuemax={all.length - 1} aria-valuenow={idx}
                  aria-valuetext={monthLabel(all[idx].month, true)} data-testid={`an-brush-${which}`}>
                  <rect x={x - 8} y={0} width={16} height={BH} fill="transparent" />
                  <rect x={x - 3} y={BH / 2 - 11} width={6} height={22} rx={3} fill="var(--c-primary)" />
                  <line x1={x - 1} x2={x - 1} y1={BH / 2 - 5} y2={BH / 2 + 5} stroke="var(--c-bg)" strokeWidth={1} />
                  <line x1={x + 1} x2={x + 1} y1={BH / 2 - 5} y2={BH / 2 + 5} stroke="var(--c-bg)" strokeWidth={1} />
                </g>
              );
            })}
          </svg>
        </div>
      )}

      <details className="mt-2 text-[0.75rem]">
        <summary className="cursor-pointer text-muted">{t("Als Tabelle")}</summary>
        <table className="mt-1 w-full max-w-md">
          <thead className="text-left text-subtle"><tr>{[t("Monat"), t("Verschickt"), t("Einladung"), t("Absage"), t("Offen")].map((x) => <th key={x} className="py-0.5 font-medium">{x}</th>)}</tr></thead>
          <tbody className="tabular-nums">{shown.map((d) => <tr key={d.month}><td>{monthLabel(d.month, true)}</td><td>{d.sent}</td><td>{d.invited}</td><td>{d.rejected}</td><td>{d.open}</td></tr>)}</tbody>
        </table>
      </details>
    </div>
  );
}
