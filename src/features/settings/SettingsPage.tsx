import { Copy, Database, LayoutGrid, Download, FlaskConical, Info, Languages, Moon, PiggyBank, Presentation, RefreshCw, RotateCcw, ShieldCheck, Sun, Type } from "lucide-react";
import { useState } from "react";
import { t, type Lang } from "@/lib/i18n";
import { api, errorMessage } from "@/lib/api";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Topbar } from "@/components/layout";
import { Button, Card, CardHeader, Dialog, Spinner, cn } from "@/components/ui";
import { EnvironmentList } from "./Onboarding";
import { AiSettingsCard, WeightsCard } from "@/features/ai/components";
import { IntegrationsCard } from "@/features/inbox/IntegrationsCard";
import { ImapCard } from "@/features/inbox/ImapCard";

export function SettingsPage() {
  const theme = useApp((s) => s.theme);
  const setTheme = useApp((s) => s.setTheme);
  const fontSize = useApp((s) => s.fontSize);
  const setFontSize = useApp((s) => s.setFontSize);
  const toast = useApp((s) => s.toast);
  const slim = useApp((s) => s.slim);
  const setSlim = useApp((s) => s.setSlim);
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
              <div>
                <p className="mb-2 flex items-center gap-1.5 text-[0.786rem] text-muted"><LayoutGrid className="size-3.5" /> {t("Funktionsumfang")}</p>
                <div className="grid grid-cols-2 gap-2" data-testid="modules">
                  {([[true, t("Schlank"), t("Bewerbungen, Mappen, Analytics")], [false, t("Alle Module"), t("inkl. Jobsuche, Postfach, KI, Workflows")]] as const).map(([on, label, sub]) => (
                    <button key={label} type="button" onClick={() => setSlim(on)} aria-pressed={slim === on}
                      className={cn("rounded-xl border px-3 py-2 text-left text-[0.857rem]", slim === on ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>
                      {label}<div className="text-[0.714rem] text-subtle">{sub}</div>
                    </button>
                  ))}
                </div>
              </div>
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
          {!slim && <>
            <AiSettingsCard />
            <WeightsCard />
            <IntegrationsCard />
            <ImapCard />
          </>}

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

          <AboutCard refresh={checkVersion + (backingUp ? 0 : 1)} />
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
          {t("Die Oberfläche ist vollständig übersetzt. Inhalte bleiben in ihrer eigenen Sprache: Dokumente, E-Mails, KI-Ergebnisse sowie Meldungen und Bausteinnamen aus dem App-Kern.")}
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

/** Phase 9: Version, Fehlerprotokoll (nur lokal) und vorhandene Sicherungen. */
function AboutCard({ refresh }: { refresh: number }) {
  const toast = useApp((s) => s.toast);
  const { data: info } = useData(() => api.appInfo(), [refresh]);
  const copy = async () => {
    if (!info) return;
    try {
      await navigator.clipboard.writeText([`CAREER OS ${info.version}`, ...info.log].join("\n"));
      toast("success", t("Protokoll kopiert"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  return (
    <Card className="col-span-2" data-testid="about-card">
      <CardHeader title={t("Über CAREER OS")} icon={<Info className="size-4" />}
        subtitle={info ? t("Version {v}", { v: info.version }) : undefined}
        action={<Button size="sm" onClick={() => void copy()} disabled={!info?.log.length}><Copy className="size-3.5" /> {t("Protokoll kopieren")}</Button>} />
      <div className="grid grid-cols-2 gap-5 px-5 pb-5 text-[0.857rem]">
        <div className="min-w-0">
          <p className="text-muted">{t("Fehlerprotokoll (nur lokal, keine Übermittlung)")}</p>
          <p className="font-mono text-[0.714rem] break-all text-subtle">{info?.log_file}</p>
          {info && !info.log.length ? (
            <p className="mt-2 text-subtle">{t("Keine Einträge – bisher keine Abstürze oder Startfehler.")}</p>
          ) : (
            <pre data-i18n="core" className="mt-2 max-h-40 overflow-auto rounded-lg bg-bg/60 p-2 font-mono text-[0.714rem] whitespace-pre-wrap">{info?.log.join("\n")}</pre>
          )}
        </div>
        <div className="min-w-0">
          <p className="text-muted">{t("Sicherungen (neueste zuerst)")}</p>
          {info && !info.backups.length && <p className="mt-2 text-subtle">{t("Noch keine Sicherung. Vor Datenbank-Updates wird automatisch eine angelegt.")}</p>}
          <ul className="mt-2 flex flex-col gap-1">
            {info?.backups.map((b) => (
              <li key={b.name} className="flex gap-2 font-mono text-[0.714rem]">
                <span className="min-w-0 flex-1 truncate" title={b.name}>{b.name}</span>
                <span className="shrink-0 text-subtle">{b.modified} · {(b.size / 1024 / 1024).toFixed(1)} MB</span>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </Card>
  );
}
