/** Excel-Übersicht übernehmen: Datei wählen (Dialog in Rust) → Vorschau mit Statusvorschlag → gewählte Zeilen anlegen. */
import { FileSpreadsheet, RefreshCw } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import type { ExcelImportPreview, ExcelImportRow } from "@/lib/types";
import { statusMeta } from "@/lib/domain/status";
import { fmtDate } from "@/lib/domain/format";
import { mutate, useApp } from "@/store";
import { Badge, Button, Dialog, Spinner, cn } from "@/components/ui";
import { t } from "@/lib/i18n";

const COLOR_LABEL: Record<ExcelImportRow["color"], { label: () => string; css: string }> = {
  red: { label: () => t("rot"), css: "var(--c-danger)" },
  purple: { label: () => t("lila"), css: "var(--c-ai)" },
  green: { label: () => t("grün"), css: "var(--c-success)" },
  other: { label: () => t("andere Farbe"), css: "var(--c-warning)" },
  none: { label: () => t("ohne Farbe"), css: "var(--c-subtle)" },
};

export function ExcelImportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const [prev, setPrev] = useState<ExcelImportPreview | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  // gewählte Blätter (Reiter); ausgeblendete und solche ohne Bewerbungen sind anfangs aus
  const [sheetsOn, setSheetsOn] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [lastFile, setLastFile] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setPrev(null);
      return;
    }
    void api.settingsGetAll().then((s) => {
      const p = typeof s["excel.import_path"] === "string" ? (s["excel.import_path"] as string) : "";
      setLastFile(p ? p.split(/[\\/]/).pop() ?? null : null);
    }).catch(() => setLastFile(null));
  }, [open]);

  const load = async (reuse: boolean) => {
    setBusy(true);
    try {
      const p = await api.excelImportPreview(reuse);
      if (!p) return;
      const on = new Set(p.sheets.filter((s) => s.usable && !s.hidden).map((s) => s.index));
      setPrev(p);
      setSheetsOn(on);
      setPicked(new Set(p.rows.filter((r) => !r.exists && on.has(r.sheet_index)).map((r) => r.id)));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const apply = async () => {
    setBusy(true);
    const ids = (prev?.rows ?? []).filter((r) => sheetsOn.has(r.sheet_index) && picked.has(r.id)).map((r) => r.id);
    const r = await mutate(() => api.excelImportApply(ids));
    setBusy(false);
    if (r) {
      toast("success", t("{n} Bewerbung(en) übernommen", { n: r.created }) + (r.skipped ? t(" · {n} schon vorhanden", { n: r.skipped }) : ""));
      onClose();
    }
  };

  const visible = useMemo(() => (prev?.rows ?? []).filter((r) => sheetsOn.has(r.sheet_index)), [prev, sheetsOn]);
  const pickedCount = visible.filter((r) => picked.has(r.id)).length;
  const multi = (prev?.sheets.filter((s) => s.usable).length ?? 0) > 1;
  const toggleSheet = (idx: number, on: boolean) => {
    const s = new Set(sheetsOn);
    const p = new Set(picked);
    const rows = (prev?.rows ?? []).filter((r) => r.sheet_index === idx);
    if (on) {
      s.add(idx);
      rows.filter((r) => !r.exists).forEach((r) => p.add(r.id));
    } else {
      s.delete(idx);
      rows.forEach((r) => p.delete(r.id));
    }
    setSheetsOn(s);
    setPicked(p);
  };

  const summary = useMemo(() => {
    const rows = visible;
    const by = (s: string[]) => rows.filter((r) => s.includes(r.status)).length;
    return { total: rows.length, open: by(["applied", "screening"]), interview: rows.filter((r) => r.steps.some((s) => s.status === "interview")).length, rejected: by(["rejected"]), exists: rows.filter((r) => r.exists).length };
  }, [visible]);

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title={t("Excel-Übersicht übernehmen")} className="w-[min(1100px,96vw)]"
      description={t("Liest deine Bewerbungsübersicht (.xlsx), auf Wunsch mehrere Blätter. Spalten werden über die Überschriften erkannt (Stelle, Unternehmen, Ort, Bewerbungsdatum, Status …). Der Status ergibt sich aus der Spalte „Status“ und der Zeilenfarbe: rot = Absage, lila = Gespräch/Einladung. Die Datei wird nur gelesen, nie verändert.")}
      footer={prev ? (
        <>
          <Button variant="ghost" onClick={() => setPrev(null)}>{t("Zurück")}</Button>
          <Button variant="primary" loading={busy} disabled={!pickedCount} onClick={() => void apply()} data-testid="excel-apply">{t("{n} Bewerbung(en) übernehmen", { n: pickedCount })}</Button>
        </>
      ) : <Button variant="ghost" onClick={onClose}>{t("Abbrechen")}</Button>}>
      {!prev ? (
        <div className="flex flex-wrap items-center gap-2 py-2">
          <Button variant="primary" onClick={() => void load(false)} loading={busy} data-testid="excel-pick"><FileSpreadsheet className="size-4" />{t("Excel-Datei wählen")}</Button>
          {lastFile && <Button onClick={() => void load(true)} disabled={busy}><RefreshCw className="size-4" />{t("„{f}“ erneut einlesen", { f: lastFile })}</Button>}
          {busy && <Spinner />}
          <p className="w-full pt-2 text-[0.75rem] text-subtle">{t("Tipp: Bereits übernommene Zeilen werden erkannt (Unternehmen, Stelle, Bewerbungsdatum) und nicht doppelt angelegt – du kannst die Datei also später erneut einlesen, um neue Zeilen zu übernehmen.")}</p>
        </div>
      ) : (
        <div className="space-y-2" data-testid="excel-preview">
          <p className="text-[0.857rem] text-muted">
            <b className="text-fg">{prev.file}</b> · {t("{n} Zeilen", { n: summary.total })} · {t("{n} offen", { n: summary.open })} · {t("{n} mit Gespräch", { n: summary.interview })} · {t("{n} Absagen", { n: summary.rejected })}
            {summary.exists > 0 && <> · <span className="text-subtle">{t("{n} schon vorhanden", { n: summary.exists })}</span></>}
          </p>
          <div className="rounded-lg border border-line px-3 py-2" data-testid="excel-sheets">
            <p className="pb-1 text-[0.75rem] font-medium text-subtle">{t("Blätter (Reiter)")}</p>
            <div className="flex flex-wrap gap-x-5 gap-y-1.5">
              {prev.sheets.map((sh) => (
                <label key={sh.index} className={cn("flex items-center gap-1.5 text-[0.786rem]", !sh.usable && "text-subtle")} title={sh.reason ?? undefined}>
                  <input type="checkbox" className="accent-[var(--c-primary)]" disabled={!sh.usable} checked={sheetsOn.has(sh.index)} onChange={(e) => toggleSheet(sh.index, e.target.checked)} data-sheet={sh.name} />
                  <b className="font-medium">{sh.name}</b>
                  <span className="text-subtle">{sh.usable ? t("{n} Zeilen", { n: sh.rows }) : t("keine Bewerbungen erkannt")}{sh.hidden && ` · ${t("ausgeblendet")}`}</span>
                </label>
              ))}
            </div>
            {prev.sheets.filter((sh) => sheetsOn.has(sh.index) && sh.notes.length).map((sh) => (
              <ul key={sh.index} className="space-y-0.5 pt-1 text-[0.75rem] text-warning">{sh.notes.map((n, i) => <li key={i}>⚠ {multi ? `${sh.name}: ` : ""}{n}</li>)}</ul>
            ))}
          </div>
          <div className="flex gap-2 text-[0.75rem]">
            <button type="button" className="text-primary hover:underline" onClick={() => setPicked(new Set(visible.filter((r) => !r.exists).map((r) => r.id)))}>{t("Alle neuen wählen")}</button>
            <button type="button" className="text-primary hover:underline" onClick={() => setPicked(new Set())}>{t("Keine")}</button>
          </div>
          <div className="max-h-[55vh] overflow-auto rounded-lg border border-line">
            <table className="w-full text-[0.786rem]">
              <thead className="sticky top-0 z-10 bg-elevated text-left text-subtle">
                <tr>{["", t("Zeile"), t("Stelle / Unternehmen"), t("Beworben"), t("Excel"), t("Übernommener Status"), t("Verlauf")].map((h, i) => <th key={i} className="px-2 py-1.5 font-medium">{h}</th>)}</tr>
              </thead>
              <tbody>
                {!visible.length && <tr><td colSpan={7} className="px-2 py-4 text-center text-subtle">{t("Kein Blatt gewählt.")}</td></tr>}
                {visible.map((r) => {
                  const meta = statusMeta(r.status);
                  const col = COLOR_LABEL[r.color];
                  return (
                    <tr key={r.id} className={cn("border-t border-line align-top", r.exists && "opacity-50")}>
                      <td className="px-2 py-1.5"><input type="checkbox" className="accent-[var(--c-primary)]" disabled={r.exists} checked={picked.has(r.id)} aria-label={t("Zeile {n} übernehmen", { n: r.row })}
                        onChange={(e) => { const n = new Set(picked); if (e.target.checked) n.add(r.id); else n.delete(r.id); setPicked(n); }} /></td>
                      <td className="px-2 py-1.5 text-subtle tabular-nums">{multi && <div className="max-w-24 truncate" title={r.sheet}>{r.sheet}</div>}{r.row}</td>
                      <td className="px-2 py-1.5">
                        <div className="font-medium">{r.position}</div>
                        <div className="text-muted">{r.company}{r.location && ` · ${r.location}`}</div>
                        {r.warnings.map((w, i) => <div key={i} className="text-warning">⚠ {w}</div>)}
                        {r.exists && <div className="text-subtle">{t("schon vorhanden – wird übersprungen")}</div>}
                      </td>
                      <td className="px-2 py-1.5 tabular-nums text-muted">{fmtDate(r.applied_on)}</td>
                      <td className="px-2 py-1.5 text-muted">
                        <span className="inline-flex items-center gap-1.5"><span className="inline-block size-2.5 rounded-full border border-line" style={{ background: col.css }} />{col.label()}</span>
                        {r.status_text && <div>„{r.status_text}“</div>}
                      </td>
                      <td className="px-2 py-1.5">
                        <Badge color={meta.color}>{meta.label}</Badge>
                        {r.status === "rejected" && r.steps.some((x) => x.status === "interview" || x.status === "second_interview") && <div className="pt-0.5 text-[0.714rem] text-subtle">{r.steps.some((x) => x.status === "second_interview") ? t("nach 2. Gespräch") : t("nach Gespräch")}</div>}
                      </td>
                      <td className="px-2 py-1.5 text-muted">{r.steps.map((s) => `${statusMeta(s.status).short}${s.date ? ` ${fmtDate(s.date)}` : ""}`).join(" → ")}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <p className="text-[0.714rem] text-subtle">{t("Schritte ohne Datum (z. B. Absage) werden als „Datum unbekannt“ vermerkt und in Prozesszeiten nicht mitgezählt. Status kannst du danach in der Schnellbearbeitung ändern.")}</p>
        </div>
      )}
    </Dialog>
  );
}
