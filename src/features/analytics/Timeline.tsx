/** Monatsverlauf: verschickte Bewerbungen, daraus Einladungen und Absagen (gruppierte Balken je Monat des Versands). */
import { useState } from "react";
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

export function Timeline({ data }: { data: Month[] }) {
  const [hover, setHover] = useState<number | null>(null);
  if (!data.length) return <p className="px-5 pb-4 text-[0.857rem] text-muted">{t("Noch keine versendeten Bewerbungen im Zeitraum.")}</p>;
  const ys = ticks(Math.max(...data.map((d) => d.sent)));
  const top = ys[ys.length - 1] || 1;
  const H = 180, padL = 30, padB = 22, groupW = Math.max(36, Math.min(72, 720 / data.length)), barW = Math.max(6, Math.min(16, (groupW - 12) / 3 - 2));
  const W = padL + data.length * groupW + 8;
  const y = (v: number) => 8 + (H - 8) * (1 - v / top);
  const h = hover != null ? data[hover] : null;
  return (
    <div className="px-5 pb-4">
      <div className="mb-2 flex flex-wrap gap-4 text-[0.75rem] text-muted" aria-hidden>
        {SERIES.map((s) => <span key={s.key} className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-3 rounded-[2px]" style={{ background: TIMELINE_COLORS[s.key] }} />{s.label()}</span>)}
      </div>
      <div className="relative overflow-x-auto">
        <svg width={W} height={H + padB} role="img" aria-label={t("Bewerbungen je Monat")} className="block text-subtle" onMouseLeave={() => setHover(null)}>
          {ys.map((v) => (
            <g key={v}>
              <line x1={padL} x2={W} y1={y(v)} y2={y(v)} stroke="currentColor" strokeOpacity={v === 0 ? 0.5 : 0.15} />
              <text x={padL - 6} y={y(v) + 3} textAnchor="end" fontSize={10} fill="currentColor">{v}</text>
            </g>
          ))}
          {data.map((d, i) => {
            const x0 = padL + i * groupW + (groupW - (barW + 2) * 3 + 2) / 2;
            return (
              <g key={d.month} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)} onBlur={() => setHover(null)} tabIndex={0} className="outline-none"
                aria-label={`${monthLabel(d.month, true)}: ${SERIES.map((s) => `${s.label()} ${d[s.key]}`).join(", ")}`}>
                <rect x={padL + i * groupW} y={0} width={groupW} height={H} fill="currentColor" fillOpacity={hover === i ? 0.06 : 0} />
                {SERIES.map((s, j) => {
                  const v = d[s.key];
                  const top = y(v), hh = H - top;
                  return v > 0 ? (
                    <path key={s.key} fill={TIMELINE_COLORS[s.key]}
                      d={`M${x0 + j * (barW + 2)},${H} V${top + Math.min(3, hh)} q0,-3 3,-3 h${barW - 6} q3,0 3,3 V${H} Z`} />
                  ) : null;
                })}
                <text x={padL + i * groupW + groupW / 2} y={H + 15} textAnchor="middle" fontSize={10} fill="currentColor">{monthLabel(d.month)}</text>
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
      <details className="mt-2 text-[0.75rem]">
        <summary className="cursor-pointer text-muted">{t("Als Tabelle")}</summary>
        <table className="mt-1 w-full max-w-md">
          <thead className="text-left text-subtle"><tr>{[t("Monat"), t("Verschickt"), t("Einladung"), t("Absage"), t("Offen")].map((x) => <th key={x} className="py-0.5 font-medium">{x}</th>)}</tr></thead>
          <tbody className="tabular-nums">{data.map((d) => <tr key={d.month}><td>{monthLabel(d.month, true)}</td><td>{d.sent}</td><td>{d.invited}</td><td>{d.rejected}</td><td>{d.open}</td></tr>)}</tbody>
        </table>
      </details>
    </div>
  );
}
