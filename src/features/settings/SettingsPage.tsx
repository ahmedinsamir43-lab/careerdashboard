import { CircleAlert, CircleCheck, CircleX, Database, Download, ExternalLink, FlaskConical, Languages, Moon, PiggyBank, Presentation, RefreshCw, RotateCcw, ShieldCheck, Sun, Type } from "lucide-react";
import { useState } from "react";
import type { EnvironmentReport } from "@/lib/types";
import { t, TRANSLATED_AREAS, type Lang } from "@/lib/i18n";
import { api, errorMessage } from "@/lib/api";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Topbar } from "@/components/layout";
import { Button, Card, CardHeader, Dialog, Spinner, cn } from "@/components/ui";
import { AiSettingsCard, WeightsCard } from "@/features/ai/components";
import { IntegrationsCard } from "@/features/inbox/IntegrationsCard";
import { ImapCard } from "@/features/inbox/ImapCard";

export function EnvironmentList({ report }: { report: EnvironmentReport }) {
  return (
    <ul className="divide-y divide-line">
      {report.items.map((it) => (
        <li key={it.id} className="flex items-start gap-3 py-3">
          {it.status === "ok" ? <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" /> : it.status === "warn" ? <CircleAlert className="mt-0.5 size-5 shrink-0 text-warning" /> : <CircleX className="mt-0.5 size-5 shrink-0 text-subtle" />}
          <div className="min-w-0 flex-1">
            <p className="text-[0.857rem] font-medium">{it.label} {!it.required && <span className="font-normal text-subtle">· {t("optional")}</span>}</p>
            <p className="text-[0.786rem] break-words text-muted">{it.detail}</p>
          </div>
          {it.help_url && it.status !== "ok" && (
            <a href={it.help_url} target="_blank" rel="noreferrer noopener" className="inline-flex shrink-0 items-center gap-1 text-[0.786rem] text-primary hover:underline">
              {t("Offizieller Download")} <ExternalLink className="size-3" />
            </a>
          )}
        </li>
      ))}
    </ul>
  );
}

/** First-Run-Assistent: prüft Komponenten, installiert aber nichts ohne Zustimmung. */
export function OnboardingDialog() {
  const done = useApp((s) => s.onboardingDone);
  const loaded = useApp((s) => s.settingsLoaded);
  const complete = useApp((s) => s.completeOnboarding);
  const { data: report, loading } = useData(() => (loaded && !done ? api.environmentCheck() : Promise.resolve(undefined)), [loaded, done]);
  return (
    <Dialog open={loaded && !done} onOpenChange={(o) => !o && complete()} title="Willkommen bei CAREER OS"
      description="Kurze Prüfung deiner Umgebung. Es wird nichts automatisch installiert – fehlende optionale Komponenten kannst du jederzeit nachrüsten."
      footer={<Button variant="primary" onClick={complete}>Los geht’s</Button>}>
      {loading || !report ? <div className="grid h-32 place-items-center"><Spinner /></div> : (
        <>
          <EnvironmentList report={report} />
          <p className="mt-3 rounded-lg bg-hover px-3 py-2 text-[0.786rem] text-muted">
            Die Kernanwendung (Bewerbungen, Profil, Dashboard) funktioniert vollständig ohne Ollama, MiKTeX und externe Konten.
            Alle Daten bleiben lokal: <span className="break-all text-fg">{report.data_dir}</span>
          </p>
        </>
      )}
    </Dialog>
  );
}

export function SettingsPage() {
  const theme = useApp((s) => s.theme);
  const setTheme = useApp((s) => s.setTheme);
  const fontSize = useApp((s) => s.fontSize);
  const setFontSize = useApp((s) => s.setFontSize);
  const toast = useApp((s) => s.toast);
  const [checkVersion, setCheckVersion] = useState(0);
  const { data: report, loading } = useData(() => api.environmentCheck(), [checkVersion]);
  const [backingUp, setBackingUp] = useState(false);

  const backup = async () => {
    setBackingUp(true);
    try {
      const path = await api.backupCreate();
      toast("success", t("Backup erstellt: {path}", { path }));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBackingUp(false);
    }
  };

  return (
    <div className="flex h-full flex-col">
      <Topbar title={t("Einstellungen")} subtitle={t("Darstellung, System, Daten und Kosten")} />
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-6">
        <div className="mx-auto grid max-w-[1200px] grid-cols-2 gap-4">
          <Card>
            <CardHeader title={t("Darstellung")} icon={<Sun className="size-4" />} />
            <div className="space-y-5 px-5 pb-5">
              <div>
                <p className="mb-2 text-[0.786rem] text-muted">{t("Farbschema")}</p>
                <div className="grid grid-cols-2 gap-2">
                  {([["dark", t("Dunkel (Standard)"), <Moon key="m" className="size-4" />], ["light", t("Hell"), <Sun key="s" className="size-4" />]] as const).map(([id, label, icon]) => (
                    <button key={id} type="button" onClick={() => setTheme(id)} aria-pressed={theme === id}
                      className={cn("flex items-center gap-2 rounded-xl border px-3 py-2.5 text-[0.857rem]", theme === id ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>
                      {icon} {label}
                    </button>
                  ))}
                </div>
              </div>
              <div>
                <p className="mb-2 flex items-center gap-1.5 text-[0.786rem] text-muted"><Type className="size-3.5" /> {t("Schriftgröße")}: <b className="text-fg">{fontSize} px</b></p>
                <input type="range" min={12} max={18} step={1} value={fontSize} onChange={(e) => setFontSize(Number(e.target.value))} className="w-full accent-[var(--c-primary)]" aria-label={t("Schriftgröße")} />
              </div>
              <LanguagePicker />
            </div>
          </Card>

          <Card>
            <CardHeader title={t("Datenschutz")} icon={<ShieldCheck className="size-4" />} />
            <div className="space-y-3 px-5 pb-5 text-[0.857rem]">
              <div className="flex justify-between"><span className="text-muted">{t("Cloud-KI (Gemini, Claude, OpenAI)")}</span><b>{t("deaktiviert")}</b></div>
              <div className="flex justify-between"><span className="text-muted">{t("Externe Datenübermittlung durch KI")}</span><b>{t("keine")}</b></div>
              <div className="flex justify-between"><span className="text-muted">{t("KI-Anbieter")}</span><b>{t("nur lokal (Ollama)")}</b></div>
              <p className="flex gap-2 rounded-lg bg-success/10 px-3 py-2 text-[0.786rem] text-success">
                <PiggyBank className="size-4 shrink-0" /> {t("Budget 0 € – kostenpflichtige Aufrufe sind blockiert. Alle Kernfunktionen arbeiten ohne KI.")}
              </p>
            </div>
          </Card>

          <DemoCard />
          <AiSettingsCard />
          <WeightsCard />
          <IntegrationsCard />
          <ImapCard />

          <Card className="col-span-2">
            <CardHeader title={t("Systemprüfung")} icon={<RefreshCw className="size-4" />}
              subtitle={report ? t("CAREER OS {v} · {os} · Datenbankschema v{s}", { v: report.app_version, os: report.os, s: report.schema_version }) : undefined}
              action={<Button size="sm" loading={loading} onClick={() => setCheckVersion((v) => v + 1)}><RefreshCw className="size-3.5" /> {t("Erneut prüfen")}</Button>} />
            <div className="px-5 pb-3">{report ? <EnvironmentList report={report} /> : <Spinner />}</div>
          </Card>

          <Card className="col-span-2">
            <CardHeader title={t("Daten & Backups")} icon={<Database className="size-4" />} />
            <div className="flex items-center gap-4 px-5 pb-5">
              <div className="min-w-0 flex-1 text-[0.857rem]">
                <p className="text-muted">{t("Datenverzeichnis")}</p>
                <p className="font-mono text-[0.786rem] break-all">{report?.data_dir ?? "…"}</p>
                <p className="mt-2 text-[0.75rem] text-subtle">{t("Backups werden als konsistente SQLite-Kopie im Unterordner „backups“ abgelegt. Bei Updates und Deinstallation (ohne Option „App-Daten löschen“) bleiben die Daten erhalten.")}</p>
              </div>
              <Button variant="primary" loading={backingUp} onClick={backup}><Download className="size-4" /> {t("Backup erstellen")}</Button>
            </div>
          </Card>
        </div>
      </div>
    </div>
  );
}

function LanguagePicker() {
  const lang = useApp((s) => s.lang);
  const setLanguage = useApp((s) => s.setLanguage);
  return (
    <div>
      <p className="mb-2 flex items-center gap-1.5 text-[0.786rem] text-muted"><Languages className="size-3.5" /> {t("Sprache der Oberfläche")}</p>
      <div className="grid grid-cols-2 gap-2">
        {([["de", "Deutsch"], ["en", "English"]] as [Lang, string][]).map(([id, label]) => (
          <button key={id} type="button" onClick={() => setLanguage(id)} aria-pressed={lang === id} data-testid={`lang-${id}`}
            className={cn("rounded-xl border px-3 py-2 text-[0.857rem]", lang === id ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>{label}</button>
        ))}
      </div>
      {lang === "en" && (
        <p className="mt-2 text-[0.75rem] text-subtle" data-testid="lang-coverage">
          {t("Vollständig übersetzt: {areas}. Übrige Bereiche erscheinen vorerst auf Deutsch.", { areas: TRANSLATED_AREAS.map((a) => t(a)).join(", ") })}
        </p>
      )}
    </div>
  );
}

/** Demo-Modus (O1): eigene Datenbank mit fiktiven Daten; externe Aktionen sind gesperrt. */
function DemoCard() {
  const toast = useApp((s) => s.toast);
  const navigate = useApp((s) => s.navigate);
  const [ver, setVer] = useState(0);
  const { data: st } = useData(() => api.demoStatus(), [ver]);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<null | "on" | "off" | "reset">(null);
  const run = async (mode: "on" | "off" | "reset") => {
    setBusy(true);
    try {
      await api.demoSet(mode !== "off", mode === "reset");
      setConfirm(null);
      // Alle Ansichten und Hintergrunddienste aus der neuen Datenbank neu laden
      window.location.reload();
    } catch (e) {
      toast("error", errorMessage(e));
      setVer((v) => v + 1);
    } finally {
      setBusy(false);
    }
  };
  const texts = {
    on: [t("Demo-Modus starten?"), t("Die App wechselt auf eine getrennte Demo-Datenbank mit fiktiven Daten. Deine echten Daten bleiben unverändert. Abrufe aus dem Internet, E-Mail, Kalender und Portale sind im Demo-Modus gesperrt.")],
    off: [t("Demo-Modus beenden?"), t("Die App kehrt zu deiner echten Datenbank zurück. Die Demo-Daten bleiben für die nächste Vorführung erhalten.")],
    reset: [t("Demo-Daten zurücksetzen?"), t("Alle Änderungen in der Demo-Datenbank werden verworfen und die fiktiven Beispieldaten neu angelegt.")],
  } as const;
  return (
    <Card className="col-span-2" data-testid="demo-card">
      <CardHeader title={t("Demo & Projektpräsentation")} icon={<FlaskConical className="size-4" />}
        subtitle={t("Für Vorführungen: fiktive Daten statt echter Bewerbungen")} />
      <div className="flex flex-wrap items-center gap-3 px-5 pb-5 text-[0.857rem]">
        <div className="min-w-0 flex-1">
          <p>{st?.enabled ? <b className="text-ai">{t("Demo-Modus aktiv")}</b> : t("Echte Daten aktiv")}</p>
          <p className="text-[0.75rem] text-subtle">{st?.seeded_at ? t("Demo-Daten angelegt am {d}", { d: st.seeded_at.slice(0, 10) }) : t("Demo-Daten werden beim ersten Start angelegt.")}{" "}
            {t("Alle Personen und Unternehmen sind erfunden und mit „(Demo)“ markiert.")}</p>
        </div>
        <Button onClick={() => navigate("portfolio")}><Presentation className="size-4" /> {t("Projektpräsentation öffnen")}</Button>
        {st?.enabled ? (
          <>
            <Button onClick={() => setConfirm("reset")} data-testid="demo-reset"><RotateCcw className="size-4" /> {t("Zurücksetzen")}</Button>
            <Button variant="primary" onClick={() => setConfirm("off")} data-testid="demo-off">{t("Demo beenden")}</Button>
          </>
        ) : (
          <Button variant="primary" onClick={() => setConfirm("on")} data-testid="demo-on" disabled={!st}>{t("Demo starten")}</Button>
        )}
      </div>
      <Dialog open={confirm != null} onOpenChange={(o) => !o && setConfirm(null)} title={confirm ? texts[confirm][0] : ""}
        description={confirm ? texts[confirm][1] : ""}
        footer={<><Button onClick={() => setConfirm(null)}>{t("Abbrechen")}</Button><Button variant="primary" loading={busy} data-testid="demo-confirm" onClick={() => confirm && run(confirm)}>{t("Bestätigen")}</Button></>}>
        <p className="text-[0.786rem] text-subtle">{t("Laufende KI-Aufträge, Suchläufe und Workflows müssen vorher beendet sein.")}</p>
      </Dialog>
    </Card>
  );
}
