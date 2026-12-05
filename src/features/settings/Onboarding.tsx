/** First-Run-Assistent und Umgebungsliste – eigenes Modul, damit die Einstellungsseite lazy bleibt. */
import { CircleAlert, CircleCheck, CircleX, ExternalLink } from "lucide-react";
import type { EnvironmentReport } from "@/lib/types";
import { t } from "@/lib/i18n";
import { api } from "@/lib/api";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Button, Dialog, Spinner } from "@/components/ui";

export function EnvironmentList({ report }: { report: EnvironmentReport }) {
  return (
    <ul className="divide-y divide-line">
      {report.items.map((it) => (
        <li key={it.id} className="flex items-start gap-3 py-3">
          {it.status === "ok" ? <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" /> : it.status === "warn" ? <CircleAlert className="mt-0.5 size-5 shrink-0 text-warning" /> : <CircleX className="mt-0.5 size-5 shrink-0 text-subtle" />}
          <div className="min-w-0 flex-1">
            <p className="text-[0.857rem] font-medium">{it.label} {!it.required && <span className="font-normal text-subtle">· {t("optional")}</span>}</p>
            <p className="text-[0.786rem] break-words text-muted" data-i18n="core">{it.detail}</p>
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
    <Dialog open={loaded && !done} onOpenChange={(o) => !o && complete()} title={t("Willkommen bei CAREER OS")}
      description={t("Kurze Prüfung deiner Umgebung. Es wird nichts automatisch installiert – fehlende optionale Komponenten kannst du jederzeit nachrüsten.")}
      footer={<Button variant="primary" onClick={complete}>{t("Los geht’s")}</Button>}>
      {loading || !report ? <div className="grid h-32 place-items-center"><Spinner /></div> : (
        <>
          <EnvironmentList report={report} />
          <p className="mt-3 rounded-lg bg-hover px-3 py-2 text-[0.786rem] text-muted">
            {t("Die Kernanwendung (Bewerbungen, Profil, Dashboard) funktioniert vollständig ohne Ollama, MiKTeX und externe Konten.")}{" "}
            {t("Alle Daten bleiben lokal:")} <span className="break-all text-fg">{report.data_dir}</span>
          </p>
        </>
      )}
    </Dialog>
  );
}
