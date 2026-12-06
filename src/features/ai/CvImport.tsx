/** Lebenslauf-Import: LaTeX regelbasiert (ohne KI) oder Datei/Text → lokale KI → Vorschau → bestätigte Übernahme ins Profil. */
import { FileUp, ListChecks, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import type { CvImportData } from "@/lib/types";
import { mutate, useApp } from "@/store";
import { Button, Dialog, Spinner, Textarea, cn } from "@/components/ui";
import { t, tc, locale } from "@/lib/i18n";
import { AiAvailability, JobMeta, JobStatusBadge, StreamTail } from "./components";
import { MAX_CV_BYTES, pdfToText, texToText } from "./cvtext";
import { isActive, useAi, useAiJob } from "./store";

function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}

type Group = "experience" | "education" | "projects" | "skills" | "languages" | "certificates";
const GROUPS: { key: Group; label: string; line: (x: Record<string, unknown>) => string }[] = [
  { key: "experience", get label() { return t("Berufserfahrung"); }, line: (x) => `${x.title} · ${x.company}${x.start_date ? ` · ${x.start_date}–${x.current ? tc("range", "heute") : (x.end_date ?? "?")}` : ""}` },
  { key: "education", get label() { return t("Ausbildung"); }, line: (x) => [x.degree, x.field, x.institution].filter(Boolean).join(" · ") + (x.end_date ? ` · ${x.end_date}` : "") },
  { key: "projects", get label() { return t("Projekte"); }, line: (x) => [x.name, x.context ? String(x.context).slice(0, 90) + (String(x.context).length > 90 ? " …" : "") : ""].filter(Boolean).join(" · ") },
  { key: "skills", get label() { return t("Skills"); }, line: (x) => `${x.name}${x.category ? ` (${x.category})` : ""}` },
  { key: "languages", get label() { return t("Sprachen"); }, line: (x) => (x.level ? `${x.language} ${x.level}` : `${x.language} · ${t("Niveau nicht angegeben – wird als B2 gespeichert, bitte anpassen")}`) },
  { key: "certificates", get label() { return t("Zertifikate"); }, line: (x) => [x.name, x.issuer].filter(Boolean).join(" · ") },
];

export function CvImportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ai = useAi((s) => s.status);
  const toast = useApp((s) => s.toast);
  const [text, setText] = useState("");
  const [reading, setReading] = useState(false);
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useAiJob(jobId);
  // Regelbasiertes Ergebnis (LaTeX) hat Vorrang vor dem KI-Auftrag
  const [texSrc, setTexSrc] = useState<string | null>(null);
  const [parsed, setParsed] = useState<CvImportData | null>(null);
  const out: CvImportData | null = parsed ?? (job?.status === "done" ? job.output : null);
  const [picked, setPicked] = useState<Record<string, boolean>>({});
  const [applying, setApplying] = useState(false);
  const ready = !!ai?.reachable && !!ai.model;

  useEffect(() => {
    if (!out) return;
    const p: Record<string, boolean> = { headline: !!out.headline, summary: !!out.summary };
    for (const g of GROUPS) (out[g.key] ?? []).forEach((_, i) => (p[`${g.key}.${i}`] = true));
    setPicked(p);
  }, [out]);

  useEffect(() => {
    if (!open) {
      setText("");
      setJobId(null);
      setTexSrc(null);
      setParsed(null);
    }
  }, [open]);

  const load = async () => {
    const f = await pickFile(".pdf,.docx,.tex,.txt,.md");
    if (!f) return;
    if (f.size > MAX_CV_BYTES) {
      toast("error", t("Datei ist zu groß (max. 10 MB)"));
      return;
    }
    setReading(true);
    try {
      const ext = f.name.toLowerCase().split(".").pop();
      let txt: string;
      if (ext === "pdf") txt = await pdfToText(await f.arrayBuffer());
      else if (ext === "docx") txt = await api.cvDocxText(new Uint8Array(await f.arrayBuffer()));
      else if (ext === "tex") {
        const src = await f.text();
        setTexSrc(src);
        txt = texToText(src);
      } else txt = await f.text();
      if (ext !== "tex") setTexSrc(null);
      if (!txt.trim()) toast("error", t("Kein Text gefunden (z. B. gescanntes PDF ohne Textebene)"));
      setText(txt.slice(0, 30000));
      setJobId(null);
      setParsed(null);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setReading(false);
    }
  };

  const parseTex = async () => {
    if (!texSrc) return;
    try {
      const r = await api.cvParseLatex(texSrc);
      const n = GROUPS.reduce((a, g) => a + (r[g.key]?.length ?? 0), 0) + (r.summary ? 1 : 0);
      if (!n) toast("error", t("In der LaTeX-Datei wurden keine Abschnitte erkannt – bitte „Mit KI auslesen“ verwenden."));
      else setParsed(r);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const analyze = async () => {
    try {
      const j = await api.aiEnqueue("cv_import", { text }, { refType: "profile", refId: 1, priority: 1 });
      setJobId(j.id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const apply = async () => {
    if (!out) return;
    const data: Record<string, unknown> = {};
    if (picked.headline) data.headline = out.headline;
    if (picked.summary) data.summary = out.summary;
    for (const g of GROUPS) data[g.key] = (out[g.key] ?? []).filter((_, i) => picked[`${g.key}.${i}`]);
    setApplying(true);
    const r = await mutate(() => api.cvImportApply(data));
    setApplying(false);
    if (r) {
      const n = Object.values(r).reduce((a, b) => a + b, 0);
      toast("success", t("{n} Einträge ins Profil übernommen (vorhandene Skills/Sprachen übersprungen)", { n }));
      onClose();
    }
  };

  const count = Object.values(picked).filter(Boolean).length;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title={t("Lebenslauf importieren")} className="w-[min(860px,94vw)]"
      description={t("Datei wird lokal gelesen und von der lokalen KI in Profilfelder übertragen. Du prüfst jeden Eintrag vor der Übernahme; nicht im Lebenslauf belegte Angaben werden verworfen.")}
      footer={out ? (
        <>
          <Button variant="ghost" onClick={() => { setJobId(null); setParsed(null); }}>{t("Zurück")}</Button>
          <Button variant="primary" loading={applying} disabled={!count} onClick={() => void apply()}>{t("{n} Einträge übernehmen", { n: count })}</Button>
        </>
      ) : (
        <>
          <Button variant="ghost" onClick={onClose}>{t("Abbrechen")}</Button>
          {texSrc && <Button variant="primary" data-testid="cv-parse-tex" onClick={() => void parseTex()}><ListChecks className="size-4" />{t("Ohne KI auslesen")}</Button>}
          <Button variant={texSrc ? "secondary" : "primary"} disabled={!ready || text.trim().length < 80 || isActive(job?.status)} onClick={() => void analyze()}><Sparkles className="size-4" />{t("Mit KI auslesen")}</Button>
        </>
      )}>
      <div className="space-y-3" data-testid="cv-import">
        <AiAvailability compact />
        {texSrc && !out && <p className="text-[0.786rem] text-muted">{t("LaTeX-Lebenslauf erkannt: „Ohne KI auslesen“ übernimmt Abschnitte, Stationen, Projekte, Kenntnisse und Sprachen regelbasiert in Sekunden – ohne Ollama.")}</p>}
        {!ready && !texSrc && <p className="text-[0.75rem] text-subtle">{t("Ohne lokale KI ist keine automatische Übertragung möglich – Tipp: die .tex-Datei des Lebenslaufs wählen (Import ohne KI) oder Einträge manuell erfassen.")}</p>}
        {!out && (
          <>
            <div className="flex items-center gap-2">
              <Button size="sm" onClick={() => void load()} loading={reading}><FileUp className="size-4" />{t("Datei wählen (PDF, DOCX, TEX, TXT)")}</Button>
              <span className="text-[0.75rem] text-subtle">{text ? t("{n} Zeichen", { n: text.length.toLocaleString(locale()) }) : t("oder Text einfügen")}</span>
            </div>
            <Textarea aria-label={t("Lebenslauftext")} value={text} onChange={(e) => setText(e.target.value)} rows={12} placeholder={t("Lebenslauftext …")} className="font-mono text-[0.786rem]" />
            {job && (
              <div className="rounded-xl border border-ai/40 bg-ai/5 p-2.5">
                <div className="flex items-center gap-2"><JobStatusBadge status={job.status} />{isActive(job.status) && <Spinner />}</div>
                {isActive(job.status) && <StreamTail id={job.id} />}
                {job.error && <p className="mt-1 text-[0.786rem] text-danger">{job.error}</p>}
              </div>
            )}
          </>
        )}
        {out && (
          <div className="max-h-[55vh] space-y-3 overflow-y-auto pr-1" data-testid="cv-preview">
            {parsed ? <p className="text-[0.75rem] text-muted">{t("Regelbasiert aus der LaTeX-Datei gelesen (ohne KI) – bitte jeden Eintrag prüfen.")}</p> : <JobMeta job={job!} />}
            {!!out._warnings?.length && <ul className="space-y-0.5 text-[0.75rem] text-warning">{out._warnings.map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
            {(["headline", "summary"] as const).filter((k) => out[k]).map((k) => (
              <Pick key={k} checked={!!picked[k]} onChange={(v) => setPicked({ ...picked, [k]: v })}
                label={<><span className="text-subtle">{k === "headline" ? t("Kopfzeile") : t("Kurzprofil")}: </span>{out[k]}<span className="text-subtle"> ({t("nur wenn im Profil leer")})</span></>} />
            ))}
            {GROUPS.map((g) => (out[g.key] ?? []).length > 0 && (
              <section key={g.key}>
                <h4 className="mb-1 text-[0.786rem] font-medium text-muted">{g.label}</h4>
                {(out[g.key] as unknown as Record<string, unknown>[]).map((x, i) => (
                  <Pick key={i} checked={!!picked[`${g.key}.${i}`]} onChange={(v) => setPicked({ ...picked, [`${g.key}.${i}`]: v })} label={g.line(x)} />
                ))}
              </section>
            ))}
            <p className="text-[0.714rem] text-subtle">{parsed ? t("Daten werden erst mit „übernehmen“ gespeichert (in einer Transaktion). Skills erhalten Niveau 3; bitte danach anpassen.") : t("KI-Vorschlag – Daten werden erst mit „übernehmen“ gespeichert (in einer Transaktion). Skills erhalten Niveau 3; bitte danach anpassen.")}</p>
          </div>
        )}
      </div>
    </Dialog>
  );
}

function Pick({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: React.ReactNode }) {
  return (
    <label className={cn("flex cursor-pointer items-start gap-2 rounded-lg px-2 py-1 text-[0.857rem] hover:bg-hover", !checked && "text-subtle")}>
      <input type="checkbox" className="mt-1 accent-[var(--c-primary)]" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span className="min-w-0 flex-1">{label}</span>
    </label>
  );
}
