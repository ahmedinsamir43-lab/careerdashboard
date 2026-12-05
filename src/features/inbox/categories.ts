import type { MailCategory } from "@/lib/types";

/** Anzeige der E-Mail-Kategorien (Farben aus den Design-Tokens). */
export const CATEGORY: Record<MailCategory, { label: string; color: string }> = {
  invitation: { label: "Einladung", color: "var(--c-primary)" },
  rejection: { label: "Absage", color: "var(--c-danger)" },
  confirmation: { label: "Eingangsbestätigung", color: "var(--c-success)" },
  request: { label: "Rückfrage", color: "var(--c-warning)" },
  offer: { label: "Angebot", color: "var(--c-ai)" },
  job_alert: { label: "Job-Alert", color: "var(--c-subtle)" },
  other: { label: "Sonstiges", color: "var(--c-muted)" },
};
