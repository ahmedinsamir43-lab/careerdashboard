import { locale, t } from "../i18n";

// Formatierer je Sprache einmal anlegen (Intl-Objekte sind teuer)
const cache = new Map<string, ReturnType<typeof build>>();
function build(loc: string) {
  return {
    date: new Intl.DateTimeFormat(loc, { day: "2-digit", month: "2-digit", year: "numeric" }),
    short: new Intl.DateTimeFormat(loc, { day: "2-digit", month: "short" }),
    time: new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" }),
    num: new Intl.NumberFormat(loc, { maximumFractionDigits: 1 }),
    eur: new Intl.NumberFormat(loc, { style: "currency", currency: "EUR", maximumFractionDigits: 2 }),
  };
}
function f() {
  const loc = locale();
  let x = cache.get(loc);
  if (!x) cache.set(loc, (x = build(loc)));
  return x;
}

/** Parst YYYY-MM-DD als lokales Datum (nicht UTC), sonst ISO-Zeitstempel. */
export function parseDate(s: string | null | undefined): Date | null {
  if (!s) return null;
  if (/^\d{4}-\d{2}-\d{2}$/.test(s)) {
    const [y, m, d] = s.split("-").map(Number);
    return new Date(y, m - 1, d);
  }
  // "2026-01-31T10:30" ohne Zone = lokale Zeit; mit Z = UTC
  const d = new Date(s);
  return Number.isNaN(d.getTime()) ? null : d;
}

export function fmtDate(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? f().date.format(d) : "–";
}

export function fmtShortDate(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? f().short.format(d) : "–";
}

export function fmtDateTime(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? `${f().date.format(d)}, ${f().time.format(d)}` : "–";
}

export function fmtTime(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? f().time.format(d) : "";
}

export function fmtNumber(n: number | null | undefined, digits = 1): string {
  if (n == null || Number.isNaN(n)) return "–";
  return digits === 1 ? f().num.format(n) : new Intl.NumberFormat(locale(), { maximumFractionDigits: digits }).format(n);
}

export function fmtPercent(n: number | null | undefined): string {
  return n == null || Number.isNaN(n) ? "–" : `${f().num.format(n * 100)} %`;
}

export function fmtEuro(n: number): string {
  return f().eur.format(n);
}

export function fmtBytes(n: number | null | undefined): string {
  if (n == null) return "–";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${f().num.format(v)} ${units[i]}`;
}

export function todayIso(now = new Date()): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

/** Lokale Zeit als "YYYY-MM-DDTHH:MM" (Format der Termin-Spalten). */
export function localDateTimeIso(d: Date): string {
  return `${todayIso(d)}T${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function daysBetween(a: Date, b: Date): number {
  return (b.getTime() - a.getTime()) / 86_400_000;
}

export function relativeDays(s: string | null | undefined, now = new Date()): string {
  const d = parseDate(s);
  if (!d) return "";
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const target = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  const diff = Math.round(daysBetween(start, target));
  if (diff === 0) return t("heute");
  if (diff === 1) return t("morgen");
  if (diff === -1) return t("gestern");
  return diff > 0 ? t("in {n} Tagen", { n: diff }) : t("vor {n} Tagen", { n: -diff });
}
