import { Globe, Import } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import type { JobPostingInput, JobSource, SearchProfile } from "@/lib/types";
import { mutate, useApp } from "@/store";
import { Badge, Button, Dialog, Field, Input, Select, Spinner, Tabs, Textarea } from "@/components/ui";
import { parseList } from "./titles";
import { useData } from "@/lib/useData";
import { SETTING_SHOW_ALERT_IMPORT } from "@/features/inbox/sync";
import { t } from "@/lib/i18n";

type Kind = "email" | "mcp" | "feed" | "url" | "manual";

const EMPTY: JobPostingInput = {
  source: "manual", external_id: "", url: "", title: "", company: "", location: "", remote_type: "", employment_type: "",
  salary_min: null, salary_max: null, salary_text: "", published_at: null, valid_through: null, description: "", tasks: "", requirements: "",
};

function summaryText(r: { found: number; new: number; duplicates: number }) {
  return t("{f} erkannt, {n} neu, {d} Dubletten", { f: r.found, n: r.new, d: r.duplicates });
}

export function ImportDialog({ open, onOpenChange, profiles }: { open: boolean; onOpenChange: (o: boolean) => void; profiles: SearchProfile[] }) {
  const settings = useData(() => api.settingsGetAll(), [open]);
  const showAlert = settings.data?.[SETTING_SHOW_ALERT_IMPORT] === true;
  const [kind, setKind] = useState<Kind>("url");
  const [text, setText] = useState("");
  const [manual, setManual] = useState<JobPostingInput>(EMPTY);
  const [profileId, setProfileId] = useState("");
  const [busy, setBusy] = useState(false);

  const readFile = async (f: File | undefined) => {
    if (!f) return;
    if (f.size > 8 * 1024 * 1024) return useApp.getState().toast("error", t("Datei ist zu groß (max. 8 MB)"));
    setText(await f.text());
  };

  const run = async () => {
    setBusy(true);
    const payload = kind === "manual" ? [{ ...manual, source: "manual" }] : text;
    const r = await mutate(() => api.discoveryImport(kind === "manual" ? "postings" : kind, payload, profileId ? Number(profileId) : null));
    setBusy(false);
    if (r) {
      useApp.getState().toast("success", t("Import: {s}", { s: summaryText(r) }));
      setText("");
      setManual(EMPTY);
      onOpenChange(false);
    }
  };

  const hints: Record<Kind, string> = {
    email: t("Job-Alert-E-Mail von Indeed, StepStone, LinkedIn, XING, stellenanzeigen.de oder der Arbeitsagentur einfügen (Text/HTML) oder als .eml/.html laden. Übernommen werden nur Stellenlinks samt Titel – Teildaten."),
    mcp: t("Ausgabe des Indeed-MCP-Connectors (z. B. aus Claude Code oder Claude.ai, Werkzeug „search_jobs“) einfügen. Die App selbst greift nicht auf den Connector zu."),
    feed: t("Inhalt eines RSS-/Atom-Feeds einfügen (für regelmäßige Abrufe die Feed-Adresse unter Quellen hinterlegen)."),
    url: t("Adresse einer einzelnen Stellenanzeige oder Karriereseite. Abgerufen werden nur Seiten außerhalb der Portale mit Automatisierungsverbot und nur bei erlaubender robots.txt."),
    manual: t("Stellenanzeige manuell erfassen."),
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title={t("Stellen importieren")} className="w-[min(760px,94vw)]"
      footer={
        <>
          <Select aria-label={t("Suchprofil für die Bewertung")} value={profileId} onChange={(e) => setProfileId(e.target.value)} className="mr-auto w-56">
            <option value="">{t("Bewertung: Master-Profil")}</option>
            {profiles.map((p) => <option key={p.id} value={p.id}>{t("Bewertung: {name}", { name: p.name })}</option>)}
          </Select>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>{t("Abbrechen")}</Button>
          <Button variant="primary" disabled={busy || (kind === "manual" ? !manual.title.trim() : !text.trim())} onClick={() => void run()}>
            {busy ? <Spinner className="text-white" /> : <Import className="size-4" />}{t("Importieren")}
          </Button>
        </>
      }>
      <Tabs<Kind>
        value={kind}
        onChange={setKind}
        className="mb-4"
        items={[
          ...(showAlert ? [{ id: "email" as const, label: t("Job-Alert") }] : []),
          { id: "mcp", label: t("MCP-Export") },
          { id: "feed", label: "Feed" },
          { id: "url", label: "URL" },
          { id: "manual", label: t("Manuell") },
        ]}
      />
      <p className="mb-3 text-[0.786rem] text-muted">{hints[kind]}</p>
      {kind === "url" ? (
        <Field label={t("Adresse")}>{(id) => <Input id={id} value={text} onChange={(e) => setText(e.target.value)} placeholder={t("https://karriere.beispiel.de/jobs/123")} />}</Field>
      ) : kind === "manual" ? (
        <PostingForm value={manual} onChange={setManual} />
      ) : (
        <div className="space-y-2">
          <Textarea aria-label={t("Importinhalt")} rows={12} value={text} onChange={(e) => setText(e.target.value)} className="font-mono text-[0.786rem]" />
          {kind === "email" && (
            <label className="inline-flex cursor-pointer items-center gap-2 text-[0.857rem] text-primary">
              <input type="file" accept=".eml,.html,.htm,.txt" className="sr-only" onChange={(e) => void readFile(e.target.files?.[0])} />
              {t("Datei laden (.eml, .html, .txt)")}
            </label>
          )}
        </div>
      )}
    </Dialog>
  );
}

function PostingForm({ value, onChange }: { value: JobPostingInput; onChange: (v: JobPostingInput) => void }) {
  const set = (k: keyof JobPostingInput, v: string) => onChange({ ...value, [k]: v });
  return (
    <div className="grid gap-3 md:grid-cols-2">
      <Field label={t("Titel")}>{(id) => <Input id={id} value={value.title} onChange={(e) => set("title", e.target.value)} />}</Field>
      <Field label={t("Unternehmen")}>{(id) => <Input id={id} value={value.company} onChange={(e) => set("company", e.target.value)} />}</Field>
      <Field label={t("Ort")}>{(id) => <Input id={id} value={value.location} onChange={(e) => set("location", e.target.value)} />}</Field>
      <Field label={t("Adresse der Anzeige")}>{(id) => <Input id={id} value={value.url} onChange={(e) => set("url", e.target.value)} />}</Field>
      <Field label={t("Arbeitsort")}>{(id) => (
        <Select id={id} value={value.remote_type} onChange={(e) => set("remote_type", e.target.value)}>
          <option value="">{t("Unbekannt")}</option><option value="onsite">{t("Vor Ort")}</option><option value="hybrid">Hybrid</option><option value="remote">Remote</option>
        </Select>
      )}</Field>
      <Field label={t("Gehalt (Text)")}>{(id) => <Input id={id} value={value.salary_text} onChange={(e) => set("salary_text", e.target.value)} />}</Field>
      <div className="md:col-span-2">
        <Field label={t("Beschreibung")} hint={t("Aufgaben/Anforderungen werden anhand der Überschriften erkannt")}>{(id) => <Textarea id={id} rows={8} value={value.description} onChange={(e) => set("description", e.target.value)} />}</Field>
      </div>
    </div>
  );
}

/** Assistierter Modus: sichtbares Browserfenster, der Nutzer navigiert selbst; übernommen wird nur die geöffnete Seite. */
export function AssistDialog({ open, onOpenChange, profiles }: { open: boolean; onOpenChange: (o: boolean) => void; profiles: SearchProfile[] }) {
  const [sources, setSources] = useState<JobSource[]>([]);
  const [source, setSource] = useState("indeed");
  const [query, setQuery] = useState("");
  const [location, setLocation] = useState("");
  const [radius, setRadius] = useState(25);
  const [opened, setOpened] = useState(false);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<JobPostingInput[] | null>(null);
  const [ready, setReady] = useState<boolean | null>(null);
  const toast = useApp((s) => s.toast);

  useEffect(() => {
    if (!open) return;
    void api.discoverySources().then((s) => setSources(s.filter((x) => x.assist_url)));
    void api.browserStatus().then((s) => setReady(!!s.node && s.playwright));
    const p = profiles[0];
    if (p) {
      setQuery((q) => q || (parseList(p.titles)[0] ?? ""));
      setLocation((l) => l || (parseList(p.regions)[0] ?? ""));
      setRadius(p.radius_km);
    }
  }, [open, profiles]);

  const doOpen = async () => {
    setBusy(true);
    try {
      await api.browserOpen(source, query, location, radius);
      setOpened(true);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const capture = async () => {
    setBusy(true);
    try {
      const r = await api.browserCapture();
      setPreview(r.postings.slice(0, 20));
      if (!r.structured) toast("info", t("Keine strukturierten Stellendaten auf der Seite – bitte Angaben prüfen und ergänzen."));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (!preview) return;
    const r = await mutate(() => api.discoveryImport("postings", preview.filter((p) => p.title.trim()), null));
    if (r) {
      toast("success", t("Übernommen: {s}", { s: summaryText(r) }));
      setPreview(null);
    }
  };
  const close = (o: boolean) => {
    if (!o && opened) void api.browserClose();
    if (!o) {
      setOpened(false);
      setPreview(null);
    }
    onOpenChange(o);
  };

  return (
    <Dialog open={open} onOpenChange={close} title={t("Assistierte Suche")} className="w-[min(760px,94vw)]"
      description={t("Öffnet die Suchseite des Portals in einem eigenen Browserfenster. Du navigierst selbst; die App liest nur auf Klick die gerade geöffnete Seite. Keine automatischen Klicks, keine Captcha-Umgehung.")}>
      {ready === false ? (
        <p className="text-[0.857rem] text-muted">{t("Der Browsermodus ist nicht eingerichtet (Job Discovery → Quellen → Browser-Automatisierung). Alternativ: Job-Alerts oder Anzeigen importieren.")}</p>
      ) : preview ? (
        <div className="space-y-4">
          <p className="text-[0.857rem] text-muted">{t("Vorschau – vor dem Speichern prüfen. Fehlende Angaben werden nicht ergänzt.")}</p>
          {preview.map((p, i) => (
            <div key={i} className="rounded-xl border border-line p-3">
              <div className="mb-2 flex items-center gap-2"><Badge>{p.source}</Badge><span className="truncate text-[0.714rem] text-subtle">{p.url}</span></div>
              <PostingForm value={p} onChange={(v) => setPreview(preview.map((x, j) => (j === i ? v : x)))} />
            </div>
          ))}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPreview(null)}>{t("Verwerfen")}</Button>
            <Button variant="primary" onClick={() => void save()}>{t("In Feed übernehmen")}</Button>
          </div>
        </div>
      ) : (
        <div className="space-y-4">
          <div className="grid gap-3 md:grid-cols-2">
            <Field label="Portal">{(id) => (
              <Select id={id} value={source} onChange={(e) => setSource(e.target.value)}>
                {sources.map((s) => <option key={s.key} value={s.key}>{s.name}</option>)}
              </Select>
            )}</Field>
            <Field label={t("Suchbegriff")}>{(id) => <Input id={id} value={query} onChange={(e) => setQuery(e.target.value)} />}</Field>
            <Field label={t("Ort")}>{(id) => <Input id={id} value={location} onChange={(e) => setLocation(e.target.value)} />}</Field>
            <Field label={t("Umkreis (km)")}>{(id) => <Input id={id} type="number" value={radius} onChange={(e) => setRadius(Number(e.target.value))} />}</Field>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" disabled={busy || !query.trim()} onClick={() => void doOpen()}>{busy && !opened ? <Spinner className="text-white" /> : <Globe className="size-4" />}{t("Browser öffnen")}</Button>
            <Button disabled={busy || !opened} onClick={() => void capture()}>{busy && opened && <Spinner />}{t("Aktuelle Seite übernehmen")}</Button>
          </div>
          <p className="text-[0.714rem] text-subtle">{t("Tipp: Öffne im Browserfenster eine einzelne Stellenanzeige und klicke dann „Aktuelle Seite übernehmen“. Das Fenster nutzt ein leeres, temporäres Profil (keine Logins).")}</p>
        </div>
      )}
    </Dialog>
  );
}
