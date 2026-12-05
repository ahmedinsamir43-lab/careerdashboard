import { useEffect, useState } from "react";
import { Clock, FileInput, Mic2, TriangleAlert } from "lucide-react";
import { api } from "@/lib/api";
import type { IvOverviewRow, IvPrep } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate } from "@/store";
import { Badge, Button, Card, CardHeader, Spinner, Textarea } from "@/components/ui";
import { fmtSeconds, placeholderCount, speakingSeconds } from "./iv";
import { t } from "@/lib/i18n";

type Texts = Pick<IvPrep, "pitch" | "pitch_en" | "motivation" | "notes">;
const pick = (p: IvPrep): Texts => ({ pitch: p.pitch, pitch_en: p.pitch_en, motivation: p.motivation, notes: p.notes });

const FIELDS: { key: keyof Texts; title: string; subtitle: string; draft?: keyof IvPrep["draft"]; timed?: boolean }[] = [
  { key: "pitch", get title() { return t("Selbstpräsentation (Deutsch)"); }, get subtitle() { return t("Person → Erfahrung → Passung → Motivation; Ziel 60–120 Sekunden"); }, draft: "pitch", timed: true },
  { key: "pitch_en", title: "Self-presentation (English)", get subtitle() { return t("Englische Fassung – Profilangaben werden unverändert übernommen"); }, draft: "pitch_en", timed: true },
  { key: "motivation", get title() { return t("Motivation"); }, get subtitle() { return t("Warum dieses Unternehmen, warum diese Rolle – mit belegten Bezugspunkten aus der Recherche"); }, draft: "motivation" },
  { key: "notes", get title() { return t("Notizen fürs Gespräch"); }, get subtitle() { return t("Ansprechpartner, Ablauf, Gehaltsrahmen, eigene Stichpunkte"); } },
];

/** V2: Selbstpräsentation und Motivation – Entwurf aus dem Profil, Platzhalter für Fehlendes. */
export function PrepView({ row }: { row: IvOverviewRow }) {
  const prep = useData(() => api.interviewPrepGet(row.id), [row.id]);
  const [texts, setTexts] = useState<Texts>({ pitch: "", pitch_en: "", motivation: "", notes: "" });
  useEffect(() => {
    if (prep.data) setTexts(pick(prep.data));
  }, [prep.data]);
  if (!prep.data) return prep.error ? <p className="text-danger">{prep.error}</p> : <div className="grid place-items-center py-10"><Spinner /></div>;
  const p = prep.data;
  const dirty = JSON.stringify(texts) !== JSON.stringify(pick(p));

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2 text-[0.786rem] text-muted">
        <span>{p.experiences === 1
          ? t("Grundlage: {n} Profilerfahrung, {quotes} belegte Rechercheergebnisse, Matching-Bericht.", { n: p.experiences, quotes: p.research_quotes })
          : t("Grundlage: {n} Profilerfahrungen, {quotes} belegte Rechercheergebnisse, Matching-Bericht.", { n: p.experiences, quotes: p.research_quotes })}</span>
        <span>{t("Fehlende Angaben stehen als {code} im Entwurf – bitte selbst ausfüllen.").split(/(\{code\})/).map((part, i) =>
          part === "{code}" ? <code key={i} className="rounded bg-hover px-1">[Platzhalter: …]</code> : part)}</span>
        <div className="ml-auto flex gap-2">
          <Button variant="ghost" size="sm" disabled={!dirty} onClick={() => setTexts(pick(p))}>{t("Verwerfen")}</Button>
          <Button variant="primary" size="sm" data-testid="prep-save" disabled={!dirty} onClick={() => void mutate(() => api.interviewPrepSave(row.id, texts), t("Vorbereitung gespeichert"))}>{t("Speichern")}</Button>
        </div>
      </div>
      <div className="grid gap-4 xl:grid-cols-2">
        {FIELDS.map((f) => {
          const value = texts[f.key];
          const secs = speakingSeconds(value);
          const ph = placeholderCount(value);
          const draft = f.draft ? p.draft[f.draft] : "";
          return (
            <Card key={f.key} data-testid={`prep-${f.key}`}>
              <CardHeader
                icon={f.timed ? <Mic2 className="size-4" /> : undefined}
                title={f.title}
                subtitle={f.subtitle}
                action={draft && (
                  <Button size="sm" data-testid={`prep-draft-${f.key}`} onClick={() => setTexts({ ...texts, [f.key]: draft })} disabled={value === draft}>
                    <FileInput className="size-4" />{value.trim() ? t("Entwurf erneut übernehmen") : t("Entwurf übernehmen")}
                  </Button>
                )}
              />
              <div className="flex flex-col gap-2 px-5 pb-4">
                <Textarea rows={f.timed ? 9 : 6} value={value} placeholder={draft ? t("Leer – „Entwurf übernehmen“ füllt einen Vorschlag aus Ihrem Profil ein.") : ""}
                  onChange={(e) => setTexts({ ...texts, [f.key]: e.target.value })} aria-label={f.title} />
                <div className="flex flex-wrap items-center gap-2 text-[0.714rem]">
                  {f.timed && (
                    <Badge color={secs > 150 ? "var(--c-warning)" : secs >= 45 ? "var(--c-success)" : undefined} data-testid={`prep-time-${f.key}`}>
                      <Clock className="size-3" />{t("ca. {time} Sprechzeit (geschätzt, 130 Wörter/Min.)", { time: fmtSeconds(secs) })}
                    </Badge>
                  )}
                  {ph > 0 && <Badge color="var(--c-warning)"><TriangleAlert className="size-3" />{t("{n} Platzhalter offen", { n: ph })}</Badge>}
                </div>
              </div>
            </Card>
          );
        })}
      </div>
    </div>
  );
}
