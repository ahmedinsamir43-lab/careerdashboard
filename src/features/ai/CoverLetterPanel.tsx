/** Anschreiben-Agent im Document Studio: Entwurf aus Profil-Fakten und Stellenanforderungen; Einfügen nur per Klick. */
import type { Editor } from "@tiptap/react";
import { FileSignature, RefreshCw, Replace, TextCursorInput } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { Button } from "@/components/ui";
import { t } from "@/lib/i18n";
import type { CoverLetterOutput } from "@/lib/types";
import { JobMeta, JobStatusBadge, StreamTail } from "./components";
import { toInsertContent } from "./patch";
import { replaceLetterBody } from "@/features/documents/latex";
import { isActive, useAi, useAiJob } from "./store";

/** `latex`: LaTeX-Brief (eigenes Muster) – statt Einfügen am Cursor wird der Brieftext zwischen Anrede und Grußformel ersetzt. */
export function CoverLetterPanel({ getEditor, applicationId, latex }: {
  getEditor: () => Editor | null;
  applicationId: number;
  latex?: { source: string; onReplace: (next: string) => Promise<void> };
}) {
  const ai = useAi((s) => s.status);
  const toast = useApp((s) => s.toast);
  const [lang, setLang] = useState<"de" | "en">("de");
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useAiJob(jobId);
  const ready = !!ai?.reachable && !!ai.model;

  // Letzten Entwurf zu dieser Bewerbung anzeigen
  useEffect(() => {
    let alive = true;
    api.coverLetterLatest(applicationId).then((j) => alive && j && setJobId(j.id)).catch(() => {});
    return () => {
      alive = false;
    };
  }, [applicationId]);

  const start = async (fresh: boolean) => {
    try {
      const j = await api.coverLetterEnqueue(applicationId, lang, fresh);
      setJobId(j.id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const out: CoverLetterOutput | null = job?.status === "done" ? job.output : null;
  const insert = () => {
    const ed = getEditor();
    if (!ed || ed.isDestroyed || !out) return;
    const text = [out.salutation, ...out.paragraphs.map((p) => p.text), out.closing].filter((s) => s?.trim()).join("\n");
    ed.chain().focus().insertContent(toInsertContent(text, false)).run();
    toast("success", t("Entwurf an der Cursorposition eingefügt (Strg+Z macht es rückgängig)"));
  };
  const replaceBody = async () => {
    if (!latex || !out) return;
    const next = replaceLetterBody(latex.source, out.paragraphs.map((p) => p.text));
    if (!next) {
      toast("error", t("Brieftext nicht gefunden: Der Brief braucht \\opening{…} und \\closing{…}."));
      return;
    }
    await latex.onReplace(next);
    toast("success", t("Brieftext ersetzt – vorheriger Stand als Version gespeichert"));
  };

  return (
    <div className="space-y-2 border-t border-line pt-3 text-[0.857rem]" data-testid="cl-panel">
      <p className="flex items-center gap-1.5 font-medium"><FileSignature className="size-4 text-ai" />{t("Anschreiben-Entwurf")}</p>
      <p className="text-[0.75rem] text-muted">{t("Nur aus belegten Profilangaben und erfüllten Anforderungen. Sätze mit unbelegten Zahlen oder fehlenden Qualifikationen werden automatisch entfernt.")}</p>
      <div className="flex gap-1.5">
        <select value={lang} onChange={(e) => setLang(e.target.value as "de" | "en")} aria-label={t("Sprache des Entwurfs")} data-testid="cl-lang"
          className="rounded-lg border border-line bg-transparent px-2 text-[0.786rem]">
          <option value="de" className="bg-nav">{t("Deutsch")}</option>
          <option value="en" className="bg-nav">{t("Englisch")}</option>
        </select>
        <Button size="sm" variant="primary" className="flex-1" data-testid="cl-start" disabled={!ready || isActive(job?.status)} onClick={() => void start(false)}>{t("Entwurf erstellen")}</Button>
      </div>
      {job && (
        <div className="rounded-xl border border-ai/40 bg-ai/5 p-2.5" data-testid="cl-result">
          <div className="flex items-center gap-2"><JobStatusBadge status={job.status} />
            {isActive(job.status) && <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void api.aiCancel(job.id).catch(() => {})}>{t("Abbrechen")}</Button>}
          </div>
          {isActive(job.status) && <StreamTail id={job.id} />}
          {job.error && <p className="mt-1 text-[0.786rem] text-danger">{job.error}</p>}
          {out && (
            <>
              <div className="mt-2 max-h-80 space-y-2 overflow-y-auto rounded-lg bg-bg/50 p-2 text-[0.786rem] leading-relaxed">
                {out.subject && <p className="font-medium">{out.subject}</p>}
                {out.salutation && <p>{out.salutation}</p>}
                {out.paragraphs.map((p, i) => (
                  <p key={i}>{p.text} {p.refs.length > 0 && <span className="text-[0.714rem] text-ai">[{p.refs.join(", ")}]</span>}</p>
                ))}
                {out.closing && <p>{out.closing}</p>}
              </div>
              {!!out._removed?.length && (
                <details className="mt-1 text-[0.75rem] text-warning">
                  <summary>{t("{n} Satz/Sätze entfernt", { n: out._removed.length })}</summary>
                  <ul className="mt-1 space-y-1">{out._removed.map((r, i) => <li key={i}><s className="text-subtle">{r.text}</s> – {r.reason}</li>)}</ul>
                </details>
              )}
              {!!out._warnings?.length && <ul className="mt-1 space-y-0.5 text-[0.75rem] text-warning">{out._warnings.map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
              <div className="mt-1"><JobMeta job={job} /></div>
              <div className="mt-2 flex gap-1.5">
                {latex ? (
                  <Button size="sm" variant="primary" data-testid="cl-replace" disabled={!out.paragraphs.length} onClick={() => void replaceBody()}
                    title={t("Ersetzt nur den Text zwischen Anrede und Grußformel; Anrede, Betreff und Kopfdaten bleiben.")}>
                    <Replace className="size-3.5" />{t("Brieftext ersetzen")}
                  </Button>
                ) : (
                  <Button size="sm" variant="primary" data-testid="cl-insert" onClick={insert}><TextCursorInput className="size-3.5" />{t("An Cursor einfügen")}</Button>
                )}
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void start(true)}><RefreshCw className="size-3.5" />{t("Neu")}</Button>
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
}
