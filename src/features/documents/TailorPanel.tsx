/**
 * „An Anzeige anpassen“ im Document Studio: Vorschläge aus Bewerbung und Profil (regelbasiert, ohne KI),
 * einzeln abwählbar; vor dem Übernehmen sichert das Backend eine Version.
 */
import { useCallback, useEffect, useState } from "react";
import { Check, RefreshCw, Target } from "lucide-react";
import { Badge, Button, Spinner } from "@/components/ui";
import { api, errorMessage } from "@/lib/api";
import { useApp } from "@/store";
import { t } from "@/lib/i18n";
import type { TailorApplied, TailorChange, TailorPlan } from "@/lib/types";

const KIND_LABEL: Record<TailorChange["kind"], string> = {
  get placeholder() { return t("Platzhalter"); },
  get date() { return t("Datum"); },
  get reorder_bullets() { return t("Reihenfolge"); },
  get reorder_skills() { return t("Kenntnisse"); },
  get add_skill() { return t("Aus Profil"); },
  get old_company() { return t("Prüfen"); },
  get old_position() { return t("Prüfen"); },
  get subject() { return t("Betreff"); },
  get recipient() { return t("Empfänger"); },
  get opening() { return t("Anrede"); },
};

export function TailorPanel({ documentId, beforeLoad, onApplied }: {
  documentId: number;
  /** Ausstehende Änderungen vorher speichern */
  beforeLoad: () => Promise<void>;
  onApplied: (r: TailorApplied) => void;
}) {
  const toast = useApp((s) => s.toast);
  const [plan, setPlan] = useState<TailorPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      await beforeLoad();
      const p = await api.tailorPreview(documentId);
      setPlan(p);
      setSel(new Set(p.changes.filter((c) => c.default).map((c) => c.id)));
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [documentId, beforeLoad]);

  useEffect(() => {
    void load();
  }, [load]);

  const apply = async () => {
    setBusy(true);
    try {
      await beforeLoad();
      const r = await api.tailorApply(documentId, [...sel]);
      onApplied(r);
      toast("success", t("{n} Anpassung(en) übernommen – vorheriger Stand als Version gesichert", { n: r.applied.length }));
      await load();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  if (error) return <p className="text-[0.857rem] text-danger" data-testid="tailor-error">{error}</p>;
  if (!plan) return <Spinner />;
  const toggle = (id: string) => setSel((s) => {
    const n = new Set(s);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    return n;
  });

  return (
    <div className="flex flex-col gap-3 text-[0.857rem]" data-testid="tailor-panel">
      <p className="text-muted">
        {t("Passt diese Kopie nach deinem Muster an die Stellenanzeige an – ohne KI und ohne neue Inhalte: Platzhalter, Datum, Reihenfolge von Stichpunkten und Kenntnissen, Kenntnisse aus deinem Profil.")}
      </p>
      {plan.changes.length === 0 ? (
        <p className="rounded-lg border border-line px-3 py-2 text-subtle" data-testid="tailor-empty">{t("Keine Anpassungen nötig.")}</p>
      ) : (
        <ul className="flex flex-col gap-2" data-testid="tailor-changes">
          {plan.changes.map((c) => (
            <li key={c.id} className="rounded-lg border border-line px-3 py-2" data-testid="tailor-change" data-kind={c.kind}>
              <label className="flex cursor-pointer items-start gap-2">
                <input type="checkbox" className="mt-0.5" checked={sel.has(c.id)} onChange={() => toggle(c.id)} aria-label={c.label} />
                <span className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="flex items-start justify-between gap-2">
                    <span className="font-medium" data-i18n="core">{c.label}</span>
                    <Badge color={c.default ? undefined : "var(--c-warning)"}>{KIND_LABEL[c.kind]}</Badge>
                  </span>
                  <ChangeDetail c={c} />
                </span>
              </label>
            </li>
          ))}
        </ul>
      )}
      <div className="flex gap-2">
        <Button size="sm" variant="primary" disabled={busy || sel.size === 0} onClick={() => void apply()} data-testid="tailor-apply">
          <Check className="size-4" /> {t("{n} übernehmen", { n: sel.size })}
        </Button>
        <Button size="sm" onClick={() => void load()} aria-label={t("Neu berechnen")}><RefreshCw className="size-4" /></Button>
      </div>

      {plan.has_job && (
        <section className="flex flex-col gap-1.5" data-testid="tailor-coverage">
          <h3 className="flex items-center gap-1.5 font-semibold"><Target className="size-4" /> {t("Begriffe der Anzeige")}</h3>
          <Terms label={t("Im Dokument")} items={plan.coverage.in_document} color="var(--c-success)" testid="cov-doc" />
          <Terms label={t("Im Profil belegt, fehlt im Dokument")} items={plan.coverage.in_profile} color="var(--c-warning)" testid="cov-profile" />
          <Terms label={t("Nicht belegt – nicht behaupten")} items={plan.coverage.missing} color="var(--c-danger)" testid="cov-missing" />
        </section>
      )}
      {plan.notes.length > 0 && (
        <ul className="flex list-disc flex-col gap-1 pl-4 text-subtle" data-testid="tailor-notes" data-i18n="core">
          {plan.notes.map((n) => <li key={n}>{n}</li>)}
        </ul>
      )}
    </div>
  );
}

function ChangeDetail({ c }: { c: TailorChange }) {
  if (c.kind === "reorder_bullets") {
    return (
      <ol className="list-decimal pl-4 text-[0.786rem] text-muted">
        {c.after.map((a, i) => <li key={i}>{a}</li>)}
      </ol>
    );
  }
  return (
    <span className="text-[0.786rem] text-muted">
      <span className="line-through decoration-danger/60">{c.before.join(" · ")}</span>
      {" → "}
      <span className="text-fg">{c.after.join(" · ")}</span>
    </span>
  );
}

function Terms({ label, items, color, testid }: { label: string; items: string[]; color: string; testid: string }) {
  if (!items.length) return null;
  return (
    <div className="flex flex-col gap-1" data-testid={testid}>
      <span className="text-[0.75rem] text-subtle">{label}</span>
      <span className="flex flex-wrap gap-1">{items.map((x) => <Badge key={x} color={color}>{x}</Badge>)}</span>
    </div>
  );
}
