import { useEffect, useMemo, useState } from "react";
import { CheckCircle2, ChevronDown, ChevronRight, ListChecks, Plus, Wand2 } from "lucide-react";
import { api } from "@/lib/api";
import type { IvCategory, IvLanguage, IvOverviewRow, IvQuestion } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, ConfirmDeleteButton, EmptyState, Field, Input, Select, Spinner, Textarea, cn } from "@/components/ui";
import { CATEGORY, CATEGORY_KEYS, STAR_FIELDS, isPrepared, isStar, scoreColor, starFilled } from "./iv";
import { t } from "@/lib/i18n";

/** V2: Fragen (fachlich, persönlich, situativ, Motivation, Rückfragen) mit STAR-Antworten. */
export function QuestionsView({ row }: { row: IvOverviewRow }) {
  const list = useData(() => api.interviewQuestions(row.id), [row.id]);
  const [lang, setLang] = useState<IvLanguage>("de");
  const [filter, setFilter] = useState<IvCategory | "all" | "open">("all");
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<number | null>(null);
  const questions = list.data ?? [];
  const shown = useMemo(
    () => questions.filter((q) => q.language === lang && (filter === "all" || (filter === "open" ? !isPrepared(q) : q.category === filter))),
    [questions, lang, filter],
  );
  const inLang = questions.filter((q) => q.language === lang);
  const prepared = inLang.filter(isPrepared).length;

  const generate = async () => {
    setBusy(true);
    const r = await mutate(() => api.interviewQuestionsGenerate(row.id, lang));
    setBusy(false);
    if (r) useApp.getState().toast("success", r.removed ? t("Fragen aktualisiert ({total} insgesamt) – bearbeitete und geübte Fragen bleiben erhalten", { total: r.total }) : t("{n} Fragen erzeugt", { n: r.added }));
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <Select aria-label={t("Sprache")} data-testid="q-lang" className="w-36" value={lang} onChange={(e) => setLang(e.target.value as IvLanguage)}>
          <option value="de">{t("Deutsch")}</option>
          <option value="en">{t("Englisch")}</option>
        </Select>
        <Button variant="primary" data-testid="q-generate" loading={busy} onClick={generate}><Wand2 className="size-4" />{inLang.length ? t("Fragen aktualisieren") : t("Fragen erzeugen")}</Button>
        <span className="text-[0.786rem] text-muted">
          {t("Aus Anzeige, Matching-Bericht, Profil und Recherche (regelbasiert). STAR-Vorschläge sind wörtlich aus Ihren Profilerfahrungen übernommen.")}
        </span>
        <div className="ml-auto text-[0.786rem] text-muted" data-testid="q-progress">{t("{done} / {n} vorbereitet", { done: prepared, n: inLang.length })}</div>
      </div>
      <div className="flex flex-wrap gap-1.5">
        {(["all", "open", ...CATEGORY_KEYS] as const).map((k) => {
          const n = k === "all" ? inLang.length : k === "open" ? inLang.length - prepared : inLang.filter((q) => q.category === k).length;
          return (
            <button key={k} type="button" onClick={() => setFilter(k)} data-testid={`q-filter-${k}`}
              className={cn("rounded-full border px-2.5 py-0.5 text-[0.786rem]", filter === k ? "border-primary bg-primary/10 text-fg" : "border-line text-muted hover:text-fg")}>
              {k === "all" ? t("Alle") : k === "open" ? t("Offen") : CATEGORY[k].label} <span className="text-subtle">{n}</span>
            </button>
          );
        })}
      </div>

      {list.loading && !list.data ? (
        <div className="grid place-items-center py-10"><Spinner /></div>
      ) : !inLang.length ? (
        <Card><EmptyState icon={<ListChecks className="size-6" />} title={t("Noch keine Fragen")}>{t("Erzeugen Sie Fragen für diese Bewerbung oder legen Sie eigene an. Tipp: Vorher Recherche und Matching ausführen.")}</EmptyState></Card>
      ) : (
        <div className="flex flex-col gap-2" data-testid="q-list">
          {shown.map((q) => <QuestionCard key={q.id} q={q} open={open === q.id} onToggle={() => setOpen(open === q.id ? null : q.id)} />)}
          {!shown.length && <p className="py-6 text-center text-[0.857rem] text-muted">{t("Keine Fragen in dieser Auswahl.")}</p>}
        </div>
      )}
      <NewQuestion appId={row.id} lang={lang} />
    </div>
  );
}

type Draft = Pick<IvQuestion, "question" | "situation" | "task" | "action" | "result" | "answer">;
const toDraft = (q: IvQuestion): Draft => ({ question: q.question, situation: q.situation, task: q.task, action: q.action, result: q.result, answer: q.answer });

function QuestionCard({ q, open, onToggle }: { q: IvQuestion; open: boolean; onToggle: () => void }) {
  const [d, setD] = useState<Draft>(toDraft(q));
  useEffect(() => setD(toDraft(q)), [q]);
  const dirty = JSON.stringify(d) !== JSON.stringify(toDraft(q));
  const star = isStar(q.category);
  const done = isPrepared(q);
  return (
    <Card className="overflow-hidden" data-testid={`q-${q.id}`}>
      <button type="button" onClick={onToggle} className="flex w-full items-start gap-3 px-4 py-3 text-left hover:bg-hover/40">
        {open ? <ChevronDown className="mt-0.5 size-4 shrink-0 text-muted" /> : <ChevronRight className="mt-0.5 size-4 shrink-0 text-muted" />}
        <div className="min-w-0 flex-1">
          <div className="text-[0.929rem]">{q.question}</div>
          {q.hint && <div className="mt-0.5 text-[0.786rem] text-muted">{q.hint}</div>}
        </div>
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
          <Badge color={CATEGORY[q.category].color}>{CATEGORY[q.category].label}</Badge>
          {star && <Badge>STAR {starFilled(q)}/4</Badge>}
          {q.practiced > 0 && <Badge color={scoreColor(q.last_score)}>{t("{n}× geübt", { n: q.practiced })}{q.last_score != null ? ` · ${Math.round(q.last_score)}` : ""}</Badge>}
          {done && <CheckCircle2 className="size-4 text-success" aria-label={t("vorbereitet")} />}
        </div>
      </button>
      {open && (
        <div className="flex flex-col gap-3 border-t border-line px-4 py-3">
          {q.source === "manual" && (
            <Field label={t("Frage")}>{(id) => <Input id={id} value={d.question} onChange={(e) => setD({ ...d, question: e.target.value })} />}</Field>
          )}
          {star && (
            <div className="grid gap-3 md:grid-cols-2">
              {STAR_FIELDS.map((f) => (
                <Field key={f.key} label={f.label} hint={f.hint}>
                  {(id) => <Textarea id={id} data-testid={`q-star-${f.key}`} rows={3} value={d[f.key]} onChange={(e) => setD({ ...d, [f.key]: e.target.value })} />}
                </Field>
              ))}
            </div>
          )}
          <Field label={star ? t("Freie Antwort / Stichpunkte (optional)") : q.category === "reverse" ? t("Notizen (warum Sie das fragen)") : t("Ihre Antwort / Stichpunkte")}>
            {(id) => <Textarea id={id} data-testid="q-answer" rows={star ? 2 : 4} value={d.answer} onChange={(e) => setD({ ...d, answer: e.target.value })} />}
          </Field>
          <div className="flex items-center gap-2">
            <span className="text-[0.714rem] text-subtle">{q.source === "rule" ? t("Regelbasiert erzeugt") : q.source === "ai" ? t("KI-Vorschlag") : t("Eigene Frage")}{q.experience_id ? ` · ${t("STAR-Vorschlag aus dem Profil")}` : ""}</span>
            <div className="ml-auto flex items-center gap-2">
              <ConfirmDeleteButton label={t("Frage löschen")} onConfirm={() => void mutate(() => api.remove("interview_question", q.id), t("Frage gelöscht"))} />
              <Button variant="ghost" size="sm" disabled={!dirty} onClick={() => setD(toDraft(q))}>{t("Verwerfen")}</Button>
              <Button variant="primary" size="sm" data-testid="q-save" disabled={!dirty || !d.question.trim()} onClick={() => void mutate(() => api.update("interview_question", q.id, d), t("Antwort gespeichert"))}>{t("Speichern")}</Button>
            </div>
          </div>
        </div>
      )}
    </Card>
  );
}

function NewQuestion({ appId, lang }: { appId: number; lang: IvLanguage }) {
  const [text, setText] = useState("");
  const [cat, setCat] = useState<IvCategory>("technical");
  const add = async () => {
    const r = await mutate(() => api.create("interview_question", { application_id: appId, category: cat, question: text.trim(), language: lang, sort_order: 999 }), t("Frage hinzugefügt"));
    if (r) setText("");
  };
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Select aria-label={t("Kategorie")} className="w-44" value={cat} onChange={(e) => setCat(e.target.value as IvCategory)}>
        {CATEGORY_KEYS.map((k) => <option key={k} value={k}>{CATEGORY[k].label}</option>)}
      </Select>
      <Input className="min-w-64 flex-1" placeholder={t("Eigene Frage hinzufügen …")} data-testid="q-new" value={text} maxLength={500}
        onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && text.trim() && void add()} />
      <Button size="sm" disabled={!text.trim()} onClick={add}><Plus className="size-4" />{t("Hinzufügen")}</Button>
    </div>
  );
}
