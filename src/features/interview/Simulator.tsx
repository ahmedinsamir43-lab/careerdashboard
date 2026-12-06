import { useEffect, useRef, useState } from "react";
import { CircleCheck, CircleX, History, Mic, Play, Sparkles, Square, Trophy, TriangleAlert } from "lucide-react";
import { api, errorMessage } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import type { IvAnswer, IvCategory, IvLanguage, IvOverviewRow, IvSession, IvSummary } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, ConfirmDeleteButton, EmptyState, Kbd, LabeledSwitch, Progress, Select, Spinner, Textarea, cn } from "@/components/ui";
import { useAi } from "../ai/store";
import { startRecording, toBase64 } from "./audio";
import { CATEGORY, CATEGORY_KEYS, fmtSeconds, scoreColor } from "./iv";
import { t } from "@/lib/i18n";

const heuristicNote = () => t("Heuristik: regelbasierte Schätzung aus Struktur, Länge, Konkretheit und Begriffen – keine Bewertung durch Menschen.");

/** V3/V4: Interview-Simulator mit Rückfragen, Analyse und Abschlussauswertung; optional Spracheingabe. */
export function SimulatorView({ row }: { row: IvOverviewRow }) {
  const sessions = useData(() => api.sessions(row.id), [row.id]);
  const [viewing, setViewing] = useState<number | null>(null);
  const active = sessions.data?.find((s) => s.status === "active");
  // Laufende Sitzung festhalten, damit nach „Beenden“ die Auswertung sichtbar bleibt
  useEffect(() => {
    if (active && viewing == null) setViewing(active.id);
  }, [active, viewing]);
  const shown = viewing ?? active?.id ?? null;

  if (shown) return <SessionView key={shown} id={shown} onClose={() => setViewing(null)} />;
  return (
    <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_380px]">
      <Setup row={row} onStarted={(id) => setViewing(id)} />
      <Card>
        <CardHeader icon={<History className="size-4" />} title={t("Bisherige Simulationen")} />
        <div className="flex flex-col px-5 pb-4">
          {!sessions.data?.length && <p className="text-[0.857rem] text-muted">{t("Noch keine Simulation.")}</p>}
          {sessions.data?.map((s) => (
            <div key={s.id} className="flex items-center gap-2 border-b border-line py-2 text-[0.857rem] last:border-0">
              <button type="button" className="min-w-0 flex-1 text-left hover:text-primary" onClick={() => setViewing(s.id)} data-testid={`sim-history-${s.id}`}>
                {fmtDateTime(s.started_at)} · {s.language.toUpperCase()} · {t("{done}/{n} beantwortet", { done: s.answered, n: s.total })}
              </button>
              {s.status === "cancelled" ? <Badge>{t("abgebrochen")}</Badge> : s.score != null ? <Badge color={scoreColor(s.score)}>{Math.round(s.score)} / 100</Badge> : null}
              <ConfirmDeleteButton label={t("Simulation löschen")} onConfirm={() => void mutate(() => api.sessionDelete(s.id), t("Simulation gelöscht"))} />
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}

function Setup({ row, onStarted }: { row: IvOverviewRow; onStarted: (id: number) => void }) {
  const ai = useAi((s) => s.status);
  const [lang, setLang] = useState<IvLanguage>("de");
  const [count, setCount] = useState(6);
  const [cats, setCats] = useState<IvCategory[]>(["personal", "motivation", "technical", "situational", "reverse"]);
  const [useAiFb, setUseAiFb] = useState(false);
  const [busy, setBusy] = useState(false);
  const toggle = (c: IvCategory) => setCats(cats.includes(c) ? cats.filter((x) => x !== c) : [...cats, c]);
  const start = async () => {
    setBusy(true);
    const s = await mutate(() => api.sessionStart({ applicationId: row.id, language: lang, count, categories: cats, useAi: useAiFb }));
    setBusy(false);
    if (s) onStarted(s.id);
  };
  return (
    <Card>
      <CardHeader icon={<Play className="size-4" />} title={t("Neue Simulation")} subtitle={t("{company} – {position}. Fragen aus „Fragen & Antworten“ (wenig geübte zuerst); ohne gespeicherte Fragen werden sie automatisch erzeugt.", { company: row.company, position: row.position })} />
      <div className="flex flex-col gap-4 px-5 pb-5">
        <div className="flex flex-wrap gap-3">
          <label className="flex items-center gap-2 text-[0.857rem]">{t("Sprache")}
            <Select className="w-32" data-testid="sim-lang" value={lang} onChange={(e) => setLang(e.target.value as IvLanguage)}>
              <option value="de">{t("Deutsch")}</option>
              <option value="en">{t("Englisch")}</option>
            </Select>
          </label>
          <label className="flex items-center gap-2 text-[0.857rem]">{t("Fragen")}
            <Select className="w-24" data-testid="sim-count" value={count} onChange={(e) => setCount(Number(e.target.value))}>
              {[3, 4, 5, 6, 8, 10, 12].map((n) => <option key={n} value={n}>{n}</option>)}
            </Select>
          </label>
        </div>
        <div className="flex flex-wrap gap-1.5">
          {CATEGORY_KEYS.map((c) => (
            <button key={c} type="button" onClick={() => toggle(c)} aria-pressed={cats.includes(c)}
              className={cn("rounded-full border px-2.5 py-0.5 text-[0.786rem]", cats.includes(c) ? "border-primary bg-primary/10 text-fg" : "border-line text-muted")}>
              {CATEGORY[c].label}
            </button>
          ))}
        </div>
        <div className="text-[0.786rem] text-muted">
          <LabeledSwitch checked={useAiFb} onChange={setUseAiFb} label={t("Zusätzliches KI-Feedback je Antwort (lokales Modell, nacheinander)")} />
          {useAiFb && !ai?.reachable && <p className="mt-1 text-warning">{t("Ollama ist nicht erreichbar – es gibt dann nur das regelbasierte Feedback.")}</p>}
        </div>
        <div><Button variant="primary" data-testid="sim-start" loading={busy} disabled={!cats.length} onClick={start}><Play className="size-4" />{t("Simulation starten")}</Button></div>
        <p className="text-[0.714rem] text-subtle">{heuristicNote()} {t("Je Frage gibt es höchstens eine Rückfrage.")}</p>
      </div>
    </Card>
  );
}

function SessionView({ id, onClose }: { id: number; onClose: () => void }) {
  const session = useData(() => api.sessionGet(id), [id]);
  const s = session.data;
  if (!s) return session.error ? <p className="text-danger">{session.error}</p> : <div className="grid place-items-center py-10"><Spinner /></div>;
  if (s.status !== "active") return <SummaryView s={s} onClose={onClose} />;
  return <ActiveSession s={s} />;
}

function ActiveSession({ s }: { s: IvSession }) {
  const [text, setText] = useState("");
  const [voice, setVoice] = useState<{ seconds: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const cur = s.current;
  const last = s.answers.length ? s.answers.reduce((a, b) => (b.id > a.id ? b : a)) : null;
  const done = s.answers.filter((a) => a.kind === "main").length;
  const toast = useApp((x) => x.toast);

  const submit = async (skip = false) => {
    setBusy(true);
    const r = await mutate(() => api.sessionAnswer(s.id, skip ? "" : text, { inputMode: voice ? "voice" : "text", durationS: voice?.seconds ?? null, skip }));
    setBusy(false);
    if (r) {
      setText("");
      setVoice(null);
      if (r.warning) toast("info", r.warning);
    }
  };
  const finish = (cancel: boolean) => void mutate(() => api.sessionFinish(s.id, cancel), cancel ? t("Simulation abgebrochen") : t("Auswertung erstellt"));

  return (
    <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_420px]">
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-2 text-[0.786rem]">
          <Badge>{s.company ?? t("Allgemein")} · {s.language.toUpperCase()}</Badge>
          <span className="text-muted" data-testid="sim-progress">{t("Frage {n} von {total}", { n: Math.min(s.position + 1, s.total), total: s.total })}</span>
          <Progress className="max-w-48" value={done / Math.max(1, s.total)} />
          <div className="ml-auto flex gap-2">
            <Button variant="ghost" size="sm" onClick={() => finish(true)}>{t("Abbrechen")}</Button>
            <Button size="sm" data-testid="sim-finish" onClick={() => finish(false)}>{t("Beenden & auswerten")}</Button>
          </div>
        </div>
        {cur ? (
          <Card className="p-5">
            <div className="mb-2 flex items-center gap-2">
              <Badge color={CATEGORY[cur.category].color}>{CATEGORY[cur.category].label}</Badge>
              {cur.kind === "followup" && <Badge color="var(--c-warning)" data-testid="sim-followup">{t("Rückfrage")}</Badge>}
            </div>
            <p className="text-[1.143rem] font-medium leading-snug" data-testid="sim-question">{cur.question}</p>
            <Textarea className="mt-4" rows={7} data-testid="sim-answer" value={text} placeholder={s.language === "en" ? "Your answer …" : "Ihre Antwort …"}
              onChange={(e) => { setText(e.target.value); }}
              onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && text.trim()) { e.preventDefault(); void submit(); } }} />
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <VoiceInput language={s.language} onText={(said, seconds) => { setText((prev) => (prev.trim() ? `${prev.trim()} ${said}` : said)); setVoice({ seconds: (voice?.seconds ?? 0) + seconds }); }} />
              <span className="text-[0.714rem] text-subtle">{t("{n} Wörter", { n: text.trim().split(/\s+/).filter(Boolean).length })}{voice ? ` · ${t("gesprochen {time}", { time: fmtSeconds(voice.seconds) })}` : ""}</span>
              <div className="ml-auto flex gap-2">
                <Button variant="ghost" size="sm" data-testid="sim-skip" disabled={busy} onClick={() => void submit(true)}>{t("Überspringen")}</Button>
                <Button variant="primary" data-testid="sim-submit" loading={busy} disabled={!text.trim()} onClick={() => void submit()}>{t("Antwort abgeben")} <Kbd>{t("Strg+Enter")}</Kbd></Button>
              </div>
            </div>
          </Card>
        ) : (
          <Card>
            <EmptyState icon={<CircleCheck className="size-6" />} title={t("Alle Fragen beantwortet")} action={<Button variant="primary" data-testid="sim-summary" onClick={() => finish(false)}><Trophy className="size-4" />{t("Auswertung erstellen")}</Button>}>
              {t("Die Auswertung fasst Punktwerte (Heuristik), Stärken und die häufigsten Verbesserungen zusammen.")}
            </EmptyState>
          </Card>
        )}
      </div>
      <div>{last ? <FeedbackCard a={last} title={t("Rückmeldung zur letzten Antwort")} /> : <Card className="p-5 text-[0.857rem] text-muted">{t("Nach jeder Antwort erscheint hier die Analyse (STAR, Länge, Konkretheit, eigene Rolle, Füllwörter).")}</Card>}</div>
    </div>
  );
}

/** Mikrofonaufnahme → lokale Transkription (whisper.cpp). Nur sichtbar aktiv, wenn verfügbar. */
function VoiceInput({ language, onText }: { language: IvLanguage; onText: (text: string, seconds: number) => void }) {
  const status = useData(() => api.speechStatus(), []);
  const rec = useRef<Awaited<ReturnType<typeof startRecording>> | null>(null);
  const [state, setState] = useState<"idle" | "recording" | "transcribing">("idle");
  const [elapsed, setElapsed] = useState(0);
  const toast = useApp((s) => s.toast);
  useEffect(() => {
    if (state !== "recording") return;
    const t0 = Date.now();
    const i = setInterval(() => setElapsed((Date.now() - t0) / 1000), 500);
    return () => clearInterval(i);
  }, [state]);
  useEffect(() => () => rec.current?.cancel(), []);
  const st = status.data;
  if (!st) return null;
  if (!st.available) {
    return (
      <Button size="sm" variant="ghost" disabled title={st.reason} data-testid="sim-voice-off"><Mic className="size-4" />{t("Spracheingabe (nicht eingerichtet)")}</Button>
    );
  }
  const start = async () => {
    try {
      rec.current = await startRecording();
      setElapsed(0);
      setState("recording");
    } catch (e) {
      toast("error", t("Mikrofon: {error}", { error: errorMessage(e) }));
    }
  };
  const stop = async () => {
    const r = rec.current;
    rec.current = null;
    if (!r) return;
    setState("transcribing");
    try {
      const { wav, seconds } = await r.stop();
      const out = await api.transcribe(toBase64(wav), language);
      onText(out.text, seconds);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setState("idle");
    }
  };
  return state === "recording" ? (
    <Button size="sm" variant="danger" onClick={() => void stop()} data-testid="sim-voice-stop"><Square className="size-3.5" />{t("Aufnahme beenden ({time})", { time: fmtSeconds(elapsed) })}</Button>
  ) : (
    <Button size="sm" loading={state === "transcribing"} onClick={() => void start()} data-testid="sim-voice" title={t("Lokal mit whisper.cpp ({model}); Audio wird nicht gespeichert", { model: st.model ?? "" })}>
      <Mic className="size-4" />{state === "transcribing" ? t("Transkribiere lokal …") : t("Sprechen")}
    </Button>
  );
}

function Check({ ok, label }: { ok: boolean; label: string }) {
  return (
    <span className={cn("inline-flex items-center gap-1 text-[0.786rem]", ok ? "text-success" : "text-muted")}>
      {ok ? <CircleCheck className="size-3.5" /> : <CircleX className="size-3.5" />}{label}
    </span>
  );
}

function FeedbackCard({ a, title }: { a: IvAnswer; title?: string }) {
  const an = a.analysis;
  const ai = a.ai;
  return (
    <Card data-testid="sim-feedback">
      <CardHeader
        title={title ?? a.question}
        subtitle={title ? a.question : undefined}
        action={<Badge color={scoreColor(an.score)} title={heuristicNote()} data-testid="sim-score">{t("{score} / 100 · Heuristik", { score: Math.round(an.score) })}</Badge>}
      />
      <div className="flex flex-col gap-3 px-5 pb-4 text-[0.857rem]">
        {title && <p className="line-clamp-4 border-l-2 border-line-strong pl-3 text-muted">{a.answer}</p>}
        {an.star.needed && (
          <div className="flex flex-wrap gap-3" data-testid="sim-star">
            <Check ok={an.star.situation} label={t("Situation")} />
            <Check ok={an.star.task} label={t("Aufgabe")} />
            <Check ok={an.star.action} label={t("Vorgehen")} />
            <Check ok={an.star.result} label={t("Ergebnis")} />
          </div>
        )}
        <div className="grid grid-cols-2 gap-x-4 gap-y-1.5">
          {an.parts.map((p) => (
            <div key={p.label}>
              <div className="flex justify-between text-[0.714rem] text-muted"><span>{p.label}</span><span>{p.points}/{p.max}</span></div>
              <Progress value={p.points / p.max} color={scoreColor((p.points / p.max) * 100)} />
            </div>
          ))}
        </div>
        <div className="flex flex-wrap gap-1.5 text-[0.714rem]">
          <Badge>{t("{n} Wörter", { n: an.words })}</Badge>
          {an.wpm != null && <Badge>{t("{n} Wörter/Min.", { n: an.wpm })}</Badge>}
          <Badge>{t("ich {ich} · wir {wir}", { ich: an.ich, wir: an.wir })}</Badge>
          {an.numbers > 0 && <Badge>{t("{n} Zahlen", { n: an.numbers })}</Badge>}
          {a.input_mode === "voice" && <Badge color="var(--c-primary)"><Mic className="size-3" />{t("gesprochen")}</Badge>}
          {an.filler_penalty > 0 && <Badge color="var(--c-warning)">{t("Füllwörter −{n}", { n: an.filler_penalty })}</Badge>}
        </div>
        {an.strengths.length > 0 && (
          <ul className="flex flex-col gap-1">{an.strengths.map((x, i) => <li key={i} className="flex gap-1.5 text-success"><CircleCheck className="mt-0.5 size-3.5 shrink-0" /><span className="text-fg">{x}</span></li>)}</ul>
        )}
        {an.improvements.length > 0 && (
          <ul className="flex flex-col gap-1" data-testid="sim-improvements">{an.improvements.map((x, i) => <li key={i} className="flex gap-1.5 text-warning"><TriangleAlert className="mt-0.5 size-3.5 shrink-0" /><span className="text-fg">{x}</span></li>)}</ul>
        )}
        {ai && (
          <div className="rounded-lg border border-ai/30 bg-ai/5 p-3" data-testid="sim-ai">
            <div className="mb-1 flex items-center gap-1.5 text-[0.786rem] font-medium text-ai"><Sparkles className="size-3.5" />{t("KI-Feedback (ergänzend, lokales Modell)")}</div>
            {(ai.status === "queued" || ai.status === "running") && <p className="flex items-center gap-2 text-muted"><Spinner />{t("wird erstellt …")}</p>}
            {ai.status === "error" && <p className="text-danger">{ai.error}</p>}
            {ai.output && (
              <div className="flex flex-col gap-1.5">
                {ai.output.strengths.map((x, i) => <p key={`s${i}`}>+ {x}</p>)}
                {ai.output.improvements.map((x, i) => <p key={`i${i}`}>→ {x}</p>)}
                {ai.output.outline.length > 0 && <ol className="list-decimal pl-5 text-muted">{ai.output.outline.map((x, i) => <li key={i}>{x}</li>)}</ol>}
                {ai.output._warnings?.map((w, i) => <p key={`w${i}`} className="text-[0.714rem] text-warning">{w}</p>)}
              </div>
            )}
          </div>
        )}
      </div>
    </Card>
  );
}

function SummaryView({ s, onClose }: { s: IvSession; onClose: () => void }) {
  const sum = s.summary as IvSummary;
  const [open, setOpen] = useState<number | null>(null);
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" onClick={onClose}>← {t("Zur Übersicht")}</Button>
        <span className="text-[0.786rem] text-muted">{s.company ?? t("Allgemein")} · {s.language.toUpperCase()} · {fmtDateTime(s.started_at)}{s.status === "cancelled" ? ` · ${t("abgebrochen")}` : ""}</span>
      </div>
      <div className="grid gap-4 lg:grid-cols-3">
        <Card className="flex flex-col items-center justify-center gap-1 p-6" data-testid="sim-result">
          <div className="text-[2.5rem] font-semibold" style={{ color: scoreColor(sum.score) }}>{sum.score != null ? Math.round(sum.score) : "–"}</div>
          <div className="text-[0.786rem] text-muted">{t("von 100 · Heuristik")}</div>
          <div className="mt-2 text-center text-[0.786rem] text-muted">
            {sum.followups === 1
              ? t("{done} von {planned} Fragen beantwortet · {n} Rückfrage", { done: sum.answered, planned: sum.planned, n: sum.followups })
              : t("{done} von {planned} Fragen beantwortet · {n} Rückfragen", { done: sum.answered, planned: sum.planned, n: sum.followups })}
            {sum.voice_answers > 0 && <> · {t("{n} gesprochen ({time})", { n: sum.voice_answers, time: fmtSeconds(sum.speaking_seconds) })}</>}
          </div>
        </Card>
        <Card>
          <CardHeader title={t("Nach Kategorie")} />
          <div className="flex flex-col gap-2 px-5 pb-4">
            {sum.by_category?.map((c) => (
              <div key={c.category}>
                <div className="flex justify-between text-[0.786rem]"><span>{CATEGORY[c.category]?.label ?? c.category} ({c.count})</span><span>{c.score}</span></div>
                <Progress value={c.score / 100} color={scoreColor(c.score)} />
              </div>
            ))}
            {!sum.by_category?.length && <p className="text-[0.786rem] text-muted">{t("Keine Antworten.")}</p>}
          </div>
        </Card>
        <Card data-testid="sim-top">
          <CardHeader title={t("Schwerpunkte fürs nächste Üben")} />
          <div className="flex flex-col gap-1.5 px-5 pb-4 text-[0.857rem]">
            {sum.top_improvements?.map((x) => <p key={x.text} className="flex gap-1.5"><TriangleAlert className="mt-0.5 size-3.5 shrink-0 text-warning" />{x.text} <span className="text-subtle">×{x.count}</span></p>)}
            {sum.top_strengths?.map((x) => <p key={x.text} className="flex gap-1.5"><CircleCheck className="mt-0.5 size-3.5 shrink-0 text-success" />{x.text} <span className="text-subtle">×{x.count}</span></p>)}
          </div>
        </Card>
      </div>
      <p className="text-[0.714rem] text-subtle">{heuristicNote()}</p>
      <div className="flex flex-col gap-2">
        {s.answers.map((a) => (
          <div key={a.id}>
            <button type="button" onClick={() => setOpen(open === a.id ? null : a.id)} className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[0.857rem] hover:bg-hover/40">
              <Badge color={CATEGORY[a.category]?.color}>{a.kind === "followup" ? t("Rückfrage") : CATEGORY[a.category]?.label}</Badge>
              <span className="min-w-0 flex-1 truncate">{a.question}</span>
              <Badge color={scoreColor(a.analysis.score)}>{Math.round(a.analysis.score)}</Badge>
            </button>
            {open === a.id && <div className="mt-2"><FeedbackCard a={a} title={t("Antwort und Analyse")} /></div>}
          </div>
        ))}
      </div>
    </div>
  );
}
