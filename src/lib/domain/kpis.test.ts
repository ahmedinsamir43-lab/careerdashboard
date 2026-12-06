import { describe, expect, it } from "vitest";
import { computeKpis, reachedStage, reminders, responseDays, weeklySubmissions } from "./kpis";
import type { ApplicationOverview, StatusHistoryEntry, Status, Task, Appointment } from "../types";

let hid = 0;
function app(id: number, status: Status, extra: Partial<ApplicationOverview> = {}): ApplicationOverview {
  return {
    id, company_id: id, company_name: `Firma ${id}`, position: "Analyst", location: "", remote_type: "onsite",
    employment_type: "", career_level: "", source: "", job_url: "", salary_min: null, salary_max: null,
    salary_currency: "EUR", status, sort_order: 0, priority: 2, match_score: null, applied_on: null, deadline: null,
    contact_name: "", contact_email: "", archived: false, created_at: "", updated_at: "", has_job_description: false,
    open_tasks: 0, total_tasks: 0, notes_count: 0, documents_count: 0, next_appointment: null, status_changed_at: null, reached_interview: false, reached_second_interview: false, ...extra,
  };
}
function h(appId: number, from: Status | null, to: Status, at: string): StatusHistoryEntry {
  return { id: ++hid, application_id: appId, from_status: from, to_status: to, changed_at: at, source: "manual", note: "" };
}

describe("computeKpis", () => {
  it("liefert Nullwerte ohne Daten", () => {
    const k = computeKpis([], []);
    expect(k.total).toBe(0);
    expect(k.invitationRate).toBeNull();
    expect(k.avgResponseDays).toBeNull();
    expect(k.funnel.every((f) => f.count === 0)).toBe(true);
  });

  it("berechnet Funnel, Quoten und Rückmeldezeit aus der Historie", () => {
    const apps = [
      app(1, "draft"),
      app(2, "applied", { applied_on: "2026-01-01" }),
      app(3, "rejected", { applied_on: "2026-01-01" }),
      app(4, "offer", { applied_on: "2026-01-01", match_score: 80 }),
      app(5, "interview", { applied_on: "2026-01-01", match_score: 60 }),
    ];
    const hist = [
      h(1, null, "draft", "2026-01-01T08:00:00Z"),
      h(2, null, "applied", "2026-01-01T08:00:00Z"),
      h(3, null, "applied", "2026-01-01T08:00:00Z"),
      // Absage nach Interview: Interview-Stufe zählt trotzdem als erreicht
      h(3, "applied", "interview", "2026-01-05T08:00:00Z"),
      h(3, "interview", "rejected", "2026-01-10T08:00:00Z"),
      h(4, null, "applied", "2026-01-01T08:00:00Z"),
      h(4, "applied", "interview", "2026-01-03T08:00:00Z"),
      h(4, "interview", "offer", "2026-01-20T08:00:00Z"),
      h(5, null, "applied", "2026-01-01T08:00:00Z"),
      h(5, "applied", "screening", "2026-01-08T08:00:00Z"),
      h(5, "screening", "interview", "2026-01-09T08:00:00Z"),
    ];
    const k = computeKpis(apps, hist);
    expect(k.total).toBe(5);
    expect(k.drafts).toBe(1);
    expect(k.submitted).toBe(4);
    expect(k.active).toBe(4); // alle außer Absage
    expect(k.reachedInterview).toBe(3);
    expect(k.invitationRate).toBeCloseTo(0.75);
    expect(k.reachedOffer).toBe(1);
    expect(k.offerRate).toBeCloseTo(0.25);
    // Rückmeldungen: 4 Tage, 2 Tage, 7 Tage → Ø 4,33
    expect(k.responsesMeasured).toBe(3);
    expect(k.avgResponseDays).toBeCloseTo(13 / 3);
    expect(k.awaitingResponse).toBe(1);
    expect(k.avgMatchScore).toBe(70);
    expect(k.funnel.map((f) => f.count)).toEqual([4, 3, 3, 1, 1, 0]);
  });

  it("übersprungene Stufen werden als erreicht gezählt", () => {
    expect(reachedStage({ status: "offer" }, [])).toBe(5);
    expect(reachedStage({ status: "rejected" }, [h(9, null, "second_interview", "2026-01-01T00:00:00Z")])).toBe(4);
  });

  it("Rückmeldezeit ignoriert Rückzug durch Bewerber", () => {
    const a = app(7, "withdrawn", { applied_on: "2026-01-01" });
    const hist = [h(7, null, "applied", "2026-01-01T00:00:00Z"), h(7, "applied", "withdrawn", "2026-01-03T00:00:00Z")];
    expect(responseDays(a, hist)).toBeNull();
  });
});

describe("weeklySubmissions", () => {
  it("ordnet Bewerbungen Kalenderwochen zu", () => {
    const now = new Date(2026, 0, 14); // Mittwoch
    const apps = [app(1, "applied", { applied_on: "2026-01-12" }), app(2, "applied", { applied_on: "2026-01-11" }), app(3, "draft")];
    const w = weeklySubmissions(apps, 3, now);
    expect(w.map((x) => x.count)).toEqual([0, 1, 1]);
    expect(w[2].label).toBe("12.01.");
  });
});

describe("reminders", () => {
  it("findet überfällige Aufgaben, nahe Termine und Fristen", () => {
    const now = new Date(2026, 0, 14, 12, 0);
    const tasks = [
      { id: 1, application_id: null, title: "Alt", due_on: "2026-01-10", done: false },
      { id: 2, application_id: null, title: "Heute", due_on: "2026-01-14", done: false },
      { id: 3, application_id: null, title: "Erledigt", due_on: "2026-01-10", done: true },
    ] as Task[];
    const appts = [
      { id: 1, application_id: 1, title: "Interview", starts_at: "2026-01-15T10:00" },
      { id: 2, application_id: 1, title: "Später", starts_at: "2026-01-20T10:00" },
    ] as Appointment[];
    const apps = [app(1, "draft", { deadline: "2026-01-16" }), app(2, "applied", { deadline: "2026-01-15" })];
    const r = reminders(tasks, appts, apps, now);
    expect(r.map((x) => x.kind)).toEqual(["task_overdue", "task_today", "appointment", "deadline"]);
  });
});
