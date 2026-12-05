import { CircleAlert, CircleCheck, CircleX, Database, Download, ExternalLink, Moon, PiggyBank, RefreshCw, ShieldCheck, Sun, Type } from "lucide-react";
import { useState } from "react";
import type { EnvironmentReport } from "@/lib/types";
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
            <p className="text-[0.857rem] font-medium">{it.label} {!it.required && <span className="font-normal text-subtle">· optional</span>}</p>
            <p className="text-[0.786rem] break-words text-muted">{it.detail}</p>
          </div>
          {it.help_url && it.status !== "ok" && (
            <a href={it.help_url} target="_blank" rel="noreferrer noopener" className="inline-flex shrink-0 items-center gap-1 text-[0.786rem] text-primary hover:underline">
              Offizieller Download <ExternalLink className="size-3" />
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
      toast("success", `Backup erstellt: ${path}`);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBackingUp(false);
    }
  };

  return (
    <div className="flex h-full flex-col">
      <Topbar title="Settings" subtitle="Darstellung, System, Daten und Kosten" />
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-6">
        <div className="mx-auto grid max-w-[1200px] grid-cols-2 gap-4">
          <Card>
            <CardHeader title="Darstellung" icon={<Sun className="size-4" />} />
            <div className="space-y-5 px-5 pb-5">
              <div>
                <p className="mb-2 text-[0.786rem] text-muted">Theme</p>
                <div className="grid grid-cols-2 gap-2">
                  {([["dark", "Dark (Standard)", <Moon key="m" className="size-4" />], ["light", "Light", <Sun key="s" className="size-4" />]] as const).map(([id, label, icon]) => (
                    <button key={id} type="button" onClick={() => setTheme(id)} aria-pressed={theme === id}
                      className={cn("flex items-center gap-2 rounded-xl border px-3 py-2.5 text-[0.857rem]", theme === id ? "border-primary bg-primary/10" : "border-line hover:border-line-strong")}>
                      {icon} {label}
                    </button>
                  ))}
                </div>
              </div>
              <div>
                <p className="mb-2 flex items-center gap-1.5 text-[0.786rem] text-muted"><Type className="size-3.5" /> Schriftgröße: <b className="text-fg">{fontSize} px</b></p>
                <input type="range" min={12} max={18} step={1} value={fontSize} onChange={(e) => setFontSize(Number(e.target.value))} className="w-full accent-[var(--c-primary)]" aria-label="Schriftgröße" />
              </div>
              <p className="text-[0.75rem] text-subtle">Sprache der Oberfläche: Deutsch. Englische Oberfläche folgt in Phase 7.</p>
            </div>
          </Card>

          <Card>
            <CardHeader title="Datenschutz" icon={<ShieldCheck className="size-4" />} />
            <div className="space-y-3 px-5 pb-5 text-[0.857rem]">
              <div className="flex justify-between"><span className="text-muted">Cloud-KI (Gemini, Claude, OpenAI)</span><b>deaktiviert</b></div>
              <div className="flex justify-between"><span className="text-muted">Externe Datenübermittlung durch KI</span><b>keine</b></div>
              <div className="flex justify-between"><span className="text-muted">KI-Anbieter</span><b>nur lokal (Ollama)</b></div>
              <p className="flex gap-2 rounded-lg bg-success/10 px-3 py-2 text-[0.786rem] text-success">
                <PiggyBank className="size-4 shrink-0" /> Budget 0 € – kostenpflichtige Aufrufe sind blockiert. Alle Kernfunktionen arbeiten ohne KI.
              </p>
            </div>
          </Card>

          <AiSettingsCard />
          <WeightsCard />
          <IntegrationsCard />
          <ImapCard />

          <Card className="col-span-2">
            <CardHeader title="Systemprüfung" icon={<RefreshCw className="size-4" />}
              subtitle={report ? `CAREER OS ${report.app_version} · ${report.os} · Datenbankschema v${report.schema_version}` : undefined}
              action={<Button size="sm" loading={loading} onClick={() => setCheckVersion((v) => v + 1)}><RefreshCw className="size-3.5" /> Erneut prüfen</Button>} />
            <div className="px-5 pb-3">{report ? <EnvironmentList report={report} /> : <Spinner />}</div>
          </Card>

          <Card className="col-span-2">
            <CardHeader title="Daten & Backups" icon={<Database className="size-4" />} />
            <div className="flex items-center gap-4 px-5 pb-5">
              <div className="min-w-0 flex-1 text-[0.857rem]">
                <p className="text-muted">Datenverzeichnis</p>
                <p className="font-mono text-[0.786rem] break-all">{report?.data_dir ?? "…"}</p>
                <p className="mt-2 text-[0.75rem] text-subtle">Backups werden als konsistente SQLite-Kopie im Unterordner „backups“ abgelegt. Bei Updates und Deinstallation (ohne Option „App-Daten löschen“) bleiben die Daten erhalten.</p>
              </div>
              <Button variant="primary" loading={backingUp} onClick={backup}><Download className="size-4" /> Backup erstellen</Button>
            </div>
          </Card>
        </div>
      </div>
    </div>
  );
}
