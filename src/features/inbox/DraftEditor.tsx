/** Antwortentwurf: bearbeiten → ausdrücklich freigeben → senden (Gmail bzw. GMX/WEB.DE per SMTP) oder im Mailprogramm öffnen. */
import { Check, ExternalLink, Send, ShieldCheck, Sparkles, Trash2, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import type { DraftIntent, EmailDetail, EmailDraft } from "@/lib/types";
import { fmtDateTime } from "@/lib/domain/format";
import { mutate, useApp } from "@/store";
import { Badge, Button, Dialog, Field, Input, Textarea, cn } from "@/components/ui";
import { isActive, useAi, useAiJob } from "@/features/ai/store";
import { JobStatusBadge, StreamTail } from "@/features/ai/components";

export const INTENTS: { id: DraftIntent; label: string }[] = [
  { id: "accept", label: "Zusagen" },
  { id: "reschedule", label: "Anderen Termin vorschlagen" },
  { id: "reply", label: "Antworten" },
  { id: "thanks", label: "Danke / Feedback erbitten" },
  { id: "decline", label: "Absagen / zurückziehen" },
  { id: "followup", label: "Nachfassen" },
];

const STATUS: Record<EmailDraft["status"], { label: string; color: string }> = {
  draft: { label: "Entwurf", color: "var(--c-muted)" },
  approved: { label: "freigegeben", color: "var(--c-success)" },
  sent: { label: "gesendet", color: "var(--c-primary)" },
  failed: { label: "Fehler", color: "var(--c-danger)" },
};

export function DraftStatus({ s }: { s: EmailDraft["status"] }) {
  return <Badge color={STATUS[s].color}>{STATUS[s].label}</Badge>;
}

/** Neuen Entwurf aus Vorlage anlegen. */
export async function createFromTemplate(intent: DraftIntent, emailId: number | null, applicationId: number | null): Promise<EmailDraft | undefined> {
  return mutate(async () => {
    const t = await api.draftTemplate({ emailId, applicationId, intent });
    return api.draftCreate({ emailId, applicationId: t.application_id ?? applicationId, to: t.to, subject: t.subject, body: t.body });
  });
}

/** `via`: Anbieter des Versandkontos (z. B. „Gmail“, „GMX“) – `null` ohne verbundenes Konto. */
export function DraftEditor({ draft, email, via, intent }: { draft: EmailDraft; email?: EmailDetail | null; via: string | null; intent?: DraftIntent }) {
  const toast = useApp((s) => s.toast);
  const [f, setF] = useState({ to: draft.to_addr, subject: draft.subject, body: draft.body });
  const [approveOpen, setApproveOpen] = useState(false);
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [aiJobId, setAiJobId] = useState<number | null>(null);
  const ai = useAi((s) => s.status);
  const job = useAiJob(aiJobId);
  useEffect(() => setF({ to: draft.to_addr, subject: draft.subject, body: draft.body }), [draft.id, draft.updated_at, draft.to_addr, draft.subject, draft.body]);
  const dirty = f.to !== draft.to_addr || f.subject !== draft.subject || f.body !== draft.body;
  const sent = draft.status === "sent";
  const placeholder = /\[[^\]\n]{2,40}\]/.exec(`${f.subject}\n${f.body}`)?.[0];

  const save = () => mutate(() => api.draftUpdate(draft.id, f), "Entwurf gespeichert");
  const approve = async () => {
    if (dirty && !(await save())) return;
    const r = await mutate(() => api.draftApprove(draft.id, true), "Entwurf freigegeben");
    if (r) {
      setApproveOpen(false);
      setChecked(false);
    }
  };
  const send = async () => {
    setBusy(true);
    await mutate(() => api.draftSend(draft.id), "E-Mail gesendet");
    setBusy(false);
  };
  const improve = async () => {
    try {
      const j = await api.aiEnqueue(
        "email",
        { intent: intent ?? "reply", draft: f.body, email_subject: email?.subject ?? "", email_body: (email?.body ?? "").slice(0, 6000), sender_name: email?.from_name ?? "", position: email?.application?.position ?? "", language: /^(Dear|Thank)/.test(f.body) ? "en" : "de" },
        { refType: "email_draft", refId: draft.id, priority: 1, fresh: true },
      );
      setAiJobId(j.id);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const proposal = job?.status === "done" ? (job.output as { subject: string; body: string; _warnings?: string[] }) : null;

  return (
    <div className="space-y-2.5 rounded-xl border border-line bg-bg/40 p-3" data-testid="draft-editor">
      <div className="flex items-center gap-2">
        <DraftStatus s={draft.status} />
        {draft.sent_at && <span className="text-[0.75rem] text-muted">gesendet {fmtDateTime(draft.sent_at)}</span>}
        {draft.approved_at && draft.status === "approved" && <span className="text-[0.75rem] text-muted">freigegeben {fmtDateTime(draft.approved_at)}</span>}
        {draft.error && <span className="truncate text-[0.75rem] text-danger">{draft.error}</span>}
        {!sent && <button type="button" aria-label="Entwurf löschen" className="ml-auto rounded p-1 text-subtle hover:text-danger" onClick={() => void mutate(() => api.draftDelete(draft.id), "Entwurf gelöscht")}><Trash2 className="size-3.5" /></button>}
      </div>
      <div className="grid grid-cols-[1fr_2fr] gap-2">
        <Field label="An">{(id) => <Input id={id} value={f.to} disabled={sent} onChange={(e) => setF({ ...f, to: e.target.value })} />}</Field>
        <Field label="Betreff">{(id) => <Input id={id} value={f.subject} disabled={sent} onChange={(e) => setF({ ...f, subject: e.target.value })} />}</Field>
      </div>
      <Textarea aria-label="Nachricht" rows={10} value={f.body} disabled={sent} onChange={(e) => setF({ ...f, body: e.target.value })} className="text-[0.857rem] leading-relaxed" />
      {placeholder && !sent && <p className="text-[0.75rem] text-warning">Platzhalter „{placeholder}“ vor der Freigabe ersetzen.</p>}

      {job && (
        <div className="rounded-lg border border-ai/40 bg-ai/5 p-2 text-[0.786rem]" data-testid="draft-ai">
          <div className="flex items-center gap-2"><Sparkles className="size-3.5 text-ai" />KI-Vorschlag<JobStatusBadge status={job.status} /></div>
          {isActive(job.status) && <StreamTail id={job.id} />}
          {job.error && <p className="text-danger">{job.error}</p>}
          {proposal && (
            <>
              <p className="mt-1 font-medium">{proposal.subject}</p>
              <p className="mt-1 whitespace-pre-wrap text-muted">{proposal.body}</p>
              {proposal._warnings?.map((w, i) => <p key={i} className="text-warning">⚠ {w}</p>)}
              <div className="mt-1.5 flex gap-1.5">
                <Button size="sm" variant="primary" onClick={() => { setF({ ...f, subject: proposal.subject, body: proposal.body }); setAiJobId(null); }}><Check className="size-3.5" />Übernehmen</Button>
                <Button size="sm" onClick={() => setAiJobId(null)}>Verwerfen</Button>
              </div>
            </>
          )}
        </div>
      )}

      {!sent && (
        <div className="flex flex-wrap items-center gap-1.5">
          <Button size="sm" disabled={!dirty} onClick={() => void save()}>Speichern</Button>
          <Button size="sm" variant="ghost" disabled={!ai?.reachable || !ai.model || isActive(job?.status)} title={!ai?.reachable ? "Lokale KI nicht verfügbar" : undefined} onClick={() => void improve()}>
            <Sparkles className="size-3.5" />Mit KI überarbeiten
          </Button>
          <span className="ml-auto" />
          {draft.status === "approved" && !dirty ? (
            <>
              <Button size="sm" variant="ghost" onClick={() => void mutate(() => api.draftApprove(draft.id, false), "Freigabe zurückgenommen")}><Undo2 className="size-3.5" />Freigabe zurücknehmen</Button>
              <Button size="sm" onClick={() => void mutate(() => api.draftMailto(draft.id))}><ExternalLink className="size-3.5" />Im Mailprogramm öffnen</Button>
              <Button size="sm" variant="primary" loading={busy} disabled={!via} title={via ? undefined : "Kein E-Mail-Konto verbunden – „Im Mailprogramm öffnen“ nutzen"} onClick={() => void send()}>
                <Send className="size-3.5" />Über {via ?? "Konto"} senden
              </Button>
            </>
          ) : (
            <Button size="sm" variant="primary" disabled={!!placeholder || !f.to.trim() || !f.body.trim()} onClick={() => setApproveOpen(true)}><ShieldCheck className="size-3.5" />Prüfen & freigeben</Button>
          )}
        </div>
      )}

      <Dialog open={approveOpen} onOpenChange={setApproveOpen} title="Entwurf freigeben"
        description="Nach der Freigabe kann die Nachricht gesendet werden. Jede spätere Änderung hebt die Freigabe wieder auf. Ohne Freigabe wird nichts versendet."
        footer={<>
          <Button variant="ghost" onClick={() => setApproveOpen(false)}>Abbrechen</Button>
          <Button variant="primary" disabled={!checked} onClick={() => void approve()}>Freigeben</Button>
        </>}>
        <div className="space-y-2 text-[0.857rem]" data-testid="approve-dialog">
          <p><span className="text-muted">An:</span> {f.to}</p>
          <p><span className="text-muted">Betreff:</span> {f.subject}</p>
          <pre className="max-h-64 overflow-y-auto rounded-lg bg-bg/50 p-2 font-sans text-[0.786rem] whitespace-pre-wrap">{f.body}</pre>
          <label className={cn("flex items-start gap-2 rounded-lg p-2", checked ? "bg-success/10" : "bg-hover")}>
            <input type="checkbox" className="mt-0.5 accent-[var(--c-primary)]" checked={checked} onChange={(e) => setChecked(e.target.checked)} />
            <span>Ich habe Empfänger und Inhalt geprüft. Die Nachricht enthält keine unzutreffenden Angaben.</span>
          </label>
        </div>
      </Dialog>
    </div>
  );
}
