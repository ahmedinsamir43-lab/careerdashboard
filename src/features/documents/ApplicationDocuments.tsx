import { useState } from "react";
import { FilePlus2, FileStack, FileText, Star, Wand2 } from "lucide-react";
import { Badge, Button, EmptyState, Spinner } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { fmtDateTime } from "@/lib/domain/format";
import type { ApplicationOverview } from "@/lib/types";
import { t, tc } from "@/lib/i18n";
import { kindLabel } from "./model";
import { copyForApplication, NewDocumentDialog } from "./DocumentsPage";

/** Dokumente einer Bewerbung (Detailansicht, D10). */
export function ApplicationDocuments({ app }: { app: ApplicationOverview }) {
  const openDocument = useApp((s) => s.openDocument);
  const openBundles = useApp((s) => s.openBundles);
  const toast = useApp((s) => s.toast);
  const [newOpen, setNewOpen] = useState(false);
  const [ver, setVer] = useState(0);
  const [preparing, setPreparing] = useState(false);
  const { data: docs } = useData(() => api.list("document", { application_id: app.id }), [app.id, ver]);
  const { data: masters } = useData(() => api.list("document", { is_master: true }), []);
  const { data: templates } = useData(() => api.list("template"), []);
  if (!docs || !masters) return <Spinner />;
  const missingKinds = masters.filter((m) => !docs.some((d) => d.parent_id === m.id));
  const hasMuster = masters.some((m) => m.kind === "cv" || m.kind === "cover_letter");

  // Lebenslauf + Anschreiben aus den Mustern erstellen und an die Anzeige anpassen
  const prepare = async () => {
    setPreparing(true);
    try {
      const r = await api.tailorPrepare(app.id);
      for (const d of r.documents) toast(d.status === "no_master" ? "error" : "success", d.message);
      setVer((v) => v + 1);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setPreparing(false);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      {docs.length === 0 ? (
        <EmptyState icon={<FileText />} title={t("Noch keine Dokumente für diese Bewerbung")}>
          {t("Erstelle eine Kopie deines Master-Lebenslaufs oder ein neues Anschreiben. Empfänger und Betreff werden aus der Bewerbung übernommen.")}
        </EmptyState>
      ) : (
        <ul className="flex flex-col gap-2">
          {docs.map((d) => (
            <li key={d.id}>
              <button type="button" onClick={() => openDocument(d.id)} className="flex w-full items-center gap-3 rounded-xl border border-line bg-card px-4 py-3 text-left hover:border-line-strong hover:bg-hover">
                <FileText className="size-4 text-subtle" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate font-medium">{d.title}</span>
                  <span className="text-[0.75rem] text-subtle">{t("Geändert {d}", { d: fmtDateTime(d.updated_at) })}</span>
                </span>
                <Badge>{kindLabel(d.kind)}</Badge>
                {d.last_compile_ok === true && <Badge color="var(--c-success)">PDF</Badge>}
                {d.last_compile_ok === false && <Badge color="var(--c-danger)">{tc("status", "Fehler")}</Badge>}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-wrap gap-2">
        <Button size="sm" variant="primary" loading={preparing} disabled={!hasMuster} onClick={() => void prepare()} data-testid="tailor-prepare"
          title={hasMuster ? t("Kopien deiner Master-Dokumente anlegen und an die Stellenanzeige anpassen (Platzhalter, Datum, Reihenfolge, Kenntnisse)") : t("Zuerst im Document Studio einen Lebenslauf bzw. ein Anschreiben als Master markieren")}>
          <Wand2 className="size-4" /> {t("Aus Muster erstellen & anpassen")}
        </Button>
        {missingKinds.map((m) => (
          <Button key={m.id} size="sm" onClick={async () => {
            const doc = await mutate(() => copyForApplication(m, app), t("Kopie erstellt"));
            if (doc) openDocument(doc.id);
          }}>
            <Star className="size-4 text-warning" /> {t("Kopie von „{title}“", { title: m.title })}
          </Button>
        ))}
        <Button size="sm" onClick={() => setNewOpen(true)}><FilePlus2 className="size-4" /> {t("Neues Dokument")}</Button>
        <Button size="sm" onClick={() => openBundles(app.id)} data-testid="open-bundles"><FileStack className="size-4" /> {t("Bewerbungsmappe (PDF)")}</Button>
      </div>
      <NewDocumentDialog open={newOpen} onOpenChange={setNewOpen} templates={templates ?? []} apps={[]} masters={masters} fixedApplication={app} />
    </div>
  );
}
