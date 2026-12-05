const dateFmt = new Intl.DateTimeFormat("de-DE", { day: "2-digit", month: "2-digit", year: "numeric" });
const shortFmt = new Intl.DateTimeFormat("de-DE", { day: "2-digit", month: "short" });
const timeFmt = new Intl.DateTimeFormat("de-DE", { hour: "2-digit", minute: "2-digit" });
const numFmt = new Intl.NumberFormat("de-DE", { maximumFractionDigits: 1 });
const eurFmt = new Intl.NumberFormat("de-DE", { style: "currency", currency: "EUR", maximumFractionDigits: 2 });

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
  return d ? dateFmt.format(d) : "–";
}

export function fmtShortDate(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? shortFmt.format(d) : "–";
}

export function fmtDateTime(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? `${dateFmt.format(d)}, ${timeFmt.format(d)}` : "–";
}

export function fmtTime(s: string | null | undefined): string {
  const d = parseDate(s);
  return d ? timeFmt.format(d) : "";
}

export function fmtNumber(n: number | null | undefined, digits = 1): string {
  if (n == null || Number.isNaN(n)) return "–";
  return digits === 1 ? numFmt.format(n) : new Intl.NumberFormat("de-DE", { maximumFractionDigits: digits }).format(n);
}

export function fmtPercent(n: number | null | undefined): string {
  return n == null || Number.isNaN(n) ? "–" : `${numFmt.format(n * 100)} %`;
}

export function fmtEuro(n: number): string {
  return eurFmt.format(n);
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
  return `${numFmt.format(v)} ${units[i]}`;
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
  if (diff === 0) return "heute";
  if (diff === 1) return "morgen";
  if (diff === -1) return "gestern";
  return diff > 0 ? `in ${diff} Tagen` : `vor ${-diff} Tagen`;
}
