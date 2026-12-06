import type { MailCategory } from "@/lib/types";
import { t, tc } from "@/lib/i18n";

/** Anzeige der E-Mail-Kategorien (Farben aus den Design-Tokens). Bezeichnungen als Getter: Übersetzung zur Renderzeit. */
export const CATEGORY: Record<MailCategory, { label: string; color: string }> = {
  invitation: { get label() { return t("Einladung"); }, color: "var(--c-primary)" },
  rejection: { get label() { return tc("mail", "Absage"); }, color: "var(--c-danger)" },
  confirmation: { get label() { return t("Eingangsbestätigung"); }, color: "var(--c-success)" },
  request: { get label() { return tc("mail", "Rückfrage"); }, color: "var(--c-warning)" },
  offer: { get label() { return t("Angebot"); }, color: "var(--c-ai)" },
  job_alert: { get label() { return t("Job-Alert"); }, color: "var(--c-subtle)" },
  other: { get label() { return t("Sonstiges"); }, color: "var(--c-muted)" },
};
