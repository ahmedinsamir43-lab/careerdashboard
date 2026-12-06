import { describe, expect, it } from "vitest";
import { QUICK, quickRows, weeksSince } from "./QuickView";
import { ticks } from "@/features/analytics/Timeline";
import { guessKind } from "@/features/documents/Bundles";
import type { ApplicationOverview, Status } from "@/lib/types";

function app(id: number, status: Status, applied_on: string | null): ApplicationOverview {
  return {
    id, company_id: id, company_name: `Firma ${id}`, position: "Analyst", location: "", remote_type: "onsite",
    employment_type: "", career_level: "", source: "", job_url: "", salary_min: null, salary_max: null, salary_currency: "EUR",
    status, sort_order: id, priority: 2, match_score: null, applied_on, deadline: null, contact_name: "",
    contact_email: "", archived: false, created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z",
    has_job_description: false, open_tasks: 0, total_tasks: 0, notes_count: 0, documents_count: 0, next_appointment: null, status_changed_at: null,
  };
}

const NOW = new Date("2026-12-01T12:00:00").getTime();

describe("Schnellbearbeitung", () => {
  it("Tasten sind eindeutig", () => {
    expect(new Set(QUICK.map((q) => q.key)).size).toBe(QUICK.length);
    expect(QUICK.map((q) => q.status)).toEqual(["applied", "screening", "interview", "rejected"]);
  });

  it("rechnet volle Wochen seit Bewerbung", () => {
    expect(weeksSince(null, NOW)).toBeNull();
    expect(weeksSince("2026-12-01", NOW)).toBe(0);
    expect(weeksSince("2026-11-17", NOW)).toBe(2);
    expect(weeksSince("2027-01-01", NOW)).toBe(0);
  });

  it("filtert nach Umfang und Alter, älteste zuerst", () => {
    const apps = [
      app(1, "applied", "2026-11-20"),
      app(2, "rejected", "2026-09-01"),
      app(3, "interview", "2026-10-01"),
      app(4, "applied", "2026-08-15"),
      app(5, "applied", null),
    ];
    expect(quickRows(apps, "open", 0, NOW).map((a) => a.id)).toEqual([4, 3, 1, 5]);
    expect(quickRows(apps, "waiting", 0, NOW).map((a) => a.id)).toEqual([4, 1, 5]);
    expect(quickRows(apps, "all", 0, NOW).map((a) => a.id)).toEqual([4, 2, 3, 1, 5]);
    expect(quickRows(apps, "waiting", 6, NOW).map((a) => a.id)).toEqual([4]);
  });
});

describe("Hilfen", () => {
  it("Achsenteilung", () => {
    expect(ticks(0)).toEqual([0]);
    expect(ticks(7)).toEqual([0, 2, 4, 6, 8]);
    expect(ticks(40)).toEqual([0, 10, 20, 30, 40]);
  });

  it("Art der Anlage aus dem Dateinamen", () => {
    expect(guessKind("Anschreiben_Firma.pdf")).toBe("cover_letter");
    expect(guessKind("Lebenslauf 2026.pdf")).toBe("cv");
    expect(guessKind("Max_CV.pdf")).toBe("cv");
    expect(guessKind("Arbeitszeugnis.pdf")).toBe("reference");
    expect(guessKind("Notenspiegel.pdf")).toBe("transcript");
    expect(guessKind("Bachelorurkunde.pdf")).toBe("certificate");
  });
});
