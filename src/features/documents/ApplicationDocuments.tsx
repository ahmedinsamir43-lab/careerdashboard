import { useState } from "react";
import { FilePlus2, FileStack, FileText, Star } from "lucide-react";
import { Badge, Button, EmptyState, Spinner } from "@/components/ui";
import { api } from "@/lib/api";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { fmtDateTime } from "@/lib/domain/format";
import type { ApplicationOverview } from "@/lib/types";
import { KIND_LABEL } from "./model";
import { copyForApplication, NewDocumentDialog } from "./DocumentsPage";

/** Dokumente einer Bewerbung (Detailansicht, D10). */
export function ApplicationDocuments({ app }: { app: ApplicationOverview }) {
  const openDocument = useApp((s) => s.openDocument);
  const openBundles = useApp((s) => s.openBundles);
  const [newOpen, setNewOpen] = useState(false);
  const { data: docs } = useData(() => api.list("document", { application_id: app.id }), [app.id]);
  const { data: masters } = useData(() => api.list("document", { is_master: true }), []);
  const { data: templates } = useData(() => api.list("template"), []);
  if (!docs || !masters) return <Spinner />;
  const missingKinds = masters.filter((m) => !docs.some((d) => d.parent_id === m.id));

  return (
    <div className="flex flex-col gap-3">
      {docs.length === 0 ? (
        <EmptyState icon={<FileText />} title="Noch keine Dokumente für diese Bewerbung">
          Erstelle eine Kopie deines Master-Lebenslaufs oder ein neues Anschreiben. Empfänger und Betreff werden aus der Bewerbung übernommen.
        </EmptyState>
      ) : (
        <ul className="flex flex-col gap-2">
          {docs.map((d) => (
            <li key={d.id}>
              <button type="button" onClick={() => openDocument(d.id)} className="flex w-full items-center gap-3 rounded-xl border border-line bg-card px-4 py-3 text-left hover:border-line-strong hover:bg-hover">
                <FileText className="size-4 text-subtle" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate font-medium">{d.title}</span>
                  <span className="text-[0.75rem] text-subtle">Geändert {fmtDateTime(d.updated_at)}</span>
                </span>
                <Badge>{KIND_LABEL[d.kind]}</Badge>
                {d.last_compile_ok === true && <Badge color="var(--c-success)">PDF</Badge>}
                {d.last_compile_ok === false && <Badge color="var(--c-danger)">Fehler</Badge>}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-wrap gap-2">
        {missingKinds.map((m) => (
          <Button key={m.id} size="sm" onClick={async () => {
            const doc = await mutate(() => copyForApplication(m, app), "Kopie erstellt");
            if (doc) openDocument(doc.id);
          }}>
            <Star className="size-4 text-warning" /> Kopie von „{m.title}“
          </Button>
        ))}
        <Button size="sm" variant="primary" onClick={() => setNewOpen(true)}><FilePlus2 className="size-4" /> Neues Dokument</Button>
        <Button size="sm" onClick={() => openBundles(app.id)} data-testid="open-bundles"><FileStack className="size-4" /> Bewerbungsmappe (PDF)</Button>
      </div>
      <NewDocumentDialog open={newOpen} onOpenChange={setNewOpen} templates={templates ?? []} apps={[]} masters={masters} fixedApplication={app} />
    </div>
  );
}
