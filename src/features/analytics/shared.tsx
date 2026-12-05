import type { ReactNode } from "react";
import { Card, Tooltip, cn } from "@/components/ui";
import { t, locale } from "@/lib/i18n";
import { useApp } from "@/store";

/** Herkunft eines Werts (B3): gemessen, manuell, berechnet – im Demo-Modus immer simuliert. */
export type Origin = "measured" | "manual" | "derived";

const ORIGIN: Record<Origin | "simulated", { label: string; color: string; hint: string }> = {
  measured: { label: "gemessen", color: "var(--c-success)", hint: "Aus deinen gespeicherten Daten bzw. der Zeitmessung berechnet" },
  manual: { label: "manuell", color: "var(--c-warning)", hint: "Von dir eingetragener Wert (z. B. Referenzzeit, Stundensatz)" },
  derived: { label: "berechnet", color: "var(--c-primary)", hint: "Aus gemessenen und manuellen Werten abgeleitet" },
  simulated: { label: "simuliert", color: "var(--c-ai)", hint: "Demo-Modus: fiktive Daten" },
};

export function OriginBadge({ origin }: { origin: Origin }) {
  const demo = useApp((s) => s.demo);
  const o = ORIGIN[demo ? "simulated" : origin];
  return (
    <Tooltip content={t(o.hint)}>
      <span className="inline-flex items-center rounded px-1 py-px text-[0.643rem] font-medium" style={{ color: o.color, background: `color-mix(in srgb, ${o.color} 14%, transparent)` }} data-origin={demo ? "simulated" : origin}>
        {t(o.label)}
      </span>
    </Tooltip>
  );
}

export function Stat({ label, value, sub, origin, className, testid }: { label: string; value: ReactNode; sub?: ReactNode; origin: Origin; className?: string; testid?: string }) {
  return (
    <Card className={cn("p-4", className)} data-testid={testid}>
      <div className="flex items-center justify-between gap-2 text-[0.75rem] text-muted">
        <span className="truncate">{label}</span>
        <OriginBadge origin={origin} />
      </div>
      <div className="mt-2 text-[1.6rem] leading-none font-semibold tracking-tight tabular-nums">{value}</div>
      {sub && <div className="mt-1.5 text-[0.714rem] text-subtle">{sub}</div>}
    </Card>
  );
}

const nf = (d: number) => new Intl.NumberFormat(locale(), { maximumFractionDigits: d });
export const num = (n: number | null | undefined, d = 1) => (n == null || Number.isNaN(n) ? "–" : nf(d).format(n));
export const pct = (n: number | null | undefined) => (n == null || Number.isNaN(n) ? "–" : `${nf(0).format(n * 100)} %`);
export const eur = (n: number | null | undefined) =>
  n == null || Number.isNaN(n) ? "–" : new Intl.NumberFormat(locale(), { style: "currency", currency: "EUR" }).format(n);
export function minutes(m: number | null | undefined): string {
  if (m == null || Number.isNaN(m)) return "–";
  const neg = m < 0;
  const a = Math.abs(m);
  const s = a >= 90 ? `${nf(1).format(a / 60)} h` : `${nf(0).format(a)} min`;
  return neg ? `−${s}` : s;
}
export const ms = (v: number | null | undefined) => (v == null ? "–" : v >= 60_000 ? `${nf(1).format(v / 60_000)} min` : `${nf(1).format(v / 1000)} s`);

/** Einfache Tabelle mit rechtsbündigen Zahlenspalten. */
export function Table({ head, rows, empty, testid }: { head: ReactNode[]; rows: ReactNode[][]; empty: string; testid?: string }) {
  if (!rows.length) return <p className="px-5 pb-4 text-[0.857rem] text-muted">{empty}</p>;
  return (
    <div className="overflow-x-auto px-5 pb-4" data-testid={testid}>
      <table className="w-full text-[0.786rem]">
        <thead>
          <tr className="border-b border-line text-subtle">
            {head.map((h, i) => <th key={i} className={cn("py-1.5 font-medium", i === 0 ? "text-left" : "text-right")}>{h}</th>)}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i} className="border-b border-line/60 last:border-0">
              {r.map((c, j) => <td key={j} className={cn("py-1.5", j === 0 ? "pr-3 text-left" : "pl-3 text-right tabular-nums")}>{c}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Bar({ value, max, color = "var(--c-primary)" }: { value: number; max: number; color?: string }) {
  return (
    <div className="h-2 overflow-hidden rounded-full bg-hover">
      <div className="h-full rounded-full transition-[width] duration-500" style={{ width: `${max > 0 ? Math.min(100, (value / max) * 100) : 0}%`, background: color }} />
    </div>
  );
}
