/** Dokument-Assistent (D12): KI-Vorschläge für markierten Text als prüfbarer Patch (annehmen/verwerfen). */
import type { Editor } from "@tiptap/react";
import { Check, Languages, RefreshCw, Scissors, SpellCheck, Sparkles, Target, Wand2, X } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { Button, cn } from "@/components/ui";
import { t, locale } from "@/lib/i18n";
import { AiAvailability, JobMeta, JobStatusBadge, StreamTail } from "./components";
import { diffWords, toInsertContent } from "./patch";
import { isActive, useAi, useAiJob } from "./store";

const ACTIONS: { id: string; label: string; icon: ReactNode; needsJob?: boolean }[] = [
  { id: "rephrase", get label() { return t("Umformulieren"); }, icon: <Wand2 className="size-3.5" /> },
  { id: "shorten", get label() { return t("Kürzen"); }, icon: <Scissors className="size-3.5" /> },
  { id: "correct", get label() { return t("Korrigieren"); }, icon: <SpellCheck className="size-3.5" /> },
  { id: "translate_en", get label() { return t("→ Englisch"); }, icon: <Languages className="size-3.5" /> },
  { id: "translate_de", get label() { return t("→ Deutsch"); }, icon: <Languages className="size-3.5" /> },
  { id: "optimize", get label() { return t("Stellenbezogen optimieren"); }, icon: <Target className="size-3.5" />, needsJob: true },
];

interface Snapshot {
  from: number;
  to: number;
  text: string;
  singleBlock: boolean;
  action: string;
}

function selectionOf(ed: Editor): Omit<Snapshot, "action"> | null {
  const { from, to, $from, $to } = ed.state.selection;
  if (from === to) return null;
  return { from, to, text: ed.state.doc.textBetween(from, to, "\n"), singleBlock: $from.sameParent($to) };
}

export function AiTextPanel({ getEditor, documentId, jobText }: { getEditor: () => Editor | null; documentId: number; jobText: string }) {
  const ai = useAi((s) => s.status);
  const toast = useApp((s) => s.toast);
  const [sel, setSel] = useState<Omit<Snapshot, "action"> | null>(null);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useAiJob(jobId);
  const ready = !!ai?.reachable && !!ai.model;

  // Auswahl im Editor verfolgen
  useEffect(() => {
    const ed = getEditor();
    if (!ed || ed.isDestroyed) {
      setSel(null);
      return;
    }
    const upd = () => setSel(selectionOf(ed));
    upd();
    ed.on("selectionUpdate", upd);
    return () => {
      ed.off("selectionUpdate", upd);
    };
  }, [getEditor]);

  const start = async (action: string, fresh = false, base?: Snapshot) => {
    const s = base ?? (sel ? { ...sel, action } : null);
    if (!s) return;
    if (s.text.length > 6000) {
      toast("error", t("Auswahl ist zu lang (max. 6000 Zeichen) – bitte in Abschnitten bearbeiten"));
      return;
    }
    try {
      const j = await api.aiEnqueue("text_editor", { action, text: s.text, ...(action === "optimize" ? { job: jobText.slice(0, 12000) } : {}) }, { refType: "document", refId: documentId, priority: 1, fresh });
      setSnap({ ...s, action });
      setJobId(j.id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const proposal: string | null = job?.status === "done" ? (job.output?.text ?? null) : null;
  const diff = useMemo(() => (snap && proposal != null ? diffWords(snap.text, proposal) : []), [snap, proposal]);

  const accept = () => {
    const ed = getEditor();
    if (!ed || ed.isDestroyed || !snap || proposal == null) return;
    const current = snap.to <= ed.state.doc.content.size ? ed.state.doc.textBetween(snap.from, snap.to, "\n") : null;
    if (current !== snap.text) {
      toast("error", t("Der markierte Text wurde inzwischen geändert – bitte erneut markieren und neu anfordern"));
      return;
    }
    ed.chain().focus().insertContentAt({ from: snap.from, to: snap.to }, toInsertContent(proposal, snap.singleBlock)).run();
    toast("success", t("Vorschlag übernommen (Strg+Z macht es rückgängig)"));
    reset();
  };
  const reset = () => {
    setSnap(null);
    setJobId(null);
  };

  return (
    <div className="space-y-3 text-[0.857rem]" data-testid="ai-panel">
      <div>
        <p className="flex items-center gap-1.5 font-medium"><Sparkles className="size-4 text-ai" />{t("Dokument-Assistent")}</p>
        <p className="mt-0.5 text-[0.75rem] text-muted">{t("Text im Editor markieren, Aktion wählen, Vorschlag prüfen. Nichts wird ohne deine Bestätigung geändert; erfundene Angaben sind unzulässig.")}</p>
      </div>
      <AiAvailability compact />
      <p className={cn("rounded-lg px-2.5 py-1.5 text-[0.75rem]", sel ? "bg-primary/10 text-fg" : "bg-hover text-subtle")}>
        {sel
          ? sel.singleBlock
            ? t("Auswahl: {n} Zeichen", { n: sel.text.length.toLocaleString(locale()) })
            : t("Auswahl: {n} Zeichen über mehrere Absätze", { n: sel.text.length.toLocaleString(locale()) })
          : t("Keine Auswahl – markiere Text im Editor.")}
      </p>
      <div className="grid grid-cols-2 gap-1.5">
        {ACTIONS.map((a) => (
          <Button key={a.id} size="sm" className={cn(a.needsJob && "col-span-2")} disabled={!ready || !sel || isActive(job?.status) || (a.needsJob && !jobText.trim())}
            title={a.needsJob && !jobText.trim() ? t("Dokument ist keiner Bewerbung mit Stellenanzeige zugeordnet") : undefined}
            onClick={() => void start(a.id)}>
            {a.icon}{a.label}
          </Button>
        ))}
      </div>

      {job && snap && (
        <div className="rounded-xl border border-ai/40 bg-ai/5 p-2.5" data-testid="ai-proposal">
          <div className="flex items-center gap-2">
            <span className="text-[0.786rem] font-medium">{ACTIONS.find((a) => a.id === snap.action)?.label}</span>
            <JobStatusBadge status={job.status} />
            {isActive(job.status) && <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void api.aiCancel(job.id).catch(() => {})}>{t("Abbrechen")}</Button>}
          </div>
          {isActive(job.status) && <StreamTail id={job.id} />}
          {job.error && <p className="mt-1 text-[0.786rem] text-danger">{job.error}</p>}
          {proposal != null && (
            <>
              <div className="mt-2 max-h-72 overflow-y-auto rounded-lg bg-bg/50 p-2 text-[0.786rem] leading-relaxed whitespace-pre-wrap">
                {diff.map((p, i) => (
                  <span key={i} className={cn(p.kind === "add" && "bg-success/20 text-success", p.kind === "del" && "bg-danger/15 text-danger line-through")}>{p.text}</span>
                ))}
              </div>
              {job.output?.notes && <p className="mt-1 text-[0.75rem] text-muted">{job.output.notes}</p>}
              {!!job.output?._warnings?.length && <ul className="mt-1 space-y-0.5 text-[0.75rem] text-warning">{(job.output._warnings as string[]).map((w, i) => <li key={i}>⚠ {w}</li>)}</ul>}
              <div className="mt-1"><JobMeta job={job} /></div>
              {!snap.singleBlock && <p className="mt-1 text-[0.714rem] text-subtle">{t("Über mehrere Absätze: Formatierung im ersetzten Bereich wird auf Standardabsätze zurückgesetzt.")}</p>}
              <div className="mt-2 flex flex-wrap gap-1.5">
                <Button size="sm" variant="primary" onClick={accept}><Check className="size-3.5" />{t("Übernehmen")}</Button>
                <Button size="sm" onClick={reset}><X className="size-3.5" />{t("Verwerfen")}</Button>
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void start(snap.action, true, snap)}><RefreshCw className="size-3.5" />{t("Neu")}</Button>
              </div>
            </>
          )}
          {(job.status === "error" || job.status === "cancelled") && <Button size="sm" className="mt-2" onClick={reset}>{t("Schließen")}</Button>}
        </div>
      )}
    </div>
  );
}
