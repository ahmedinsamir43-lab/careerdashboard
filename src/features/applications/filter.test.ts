import { describe, expect, it } from "vitest";
import { applyFilter, DEFAULT_FILTER, groupByStatus } from "./filter";
import type { ApplicationOverview, Status } from "@/lib/types";

function app(id: number, extra: Partial<ApplicationOverview> & { status?: Status } = {}): ApplicationOverview {
  return {
    id, company_id: id, company_name: `Firma ${id}`, position: "Analyst", location: "Gütersloh", remote_type: "onsite",
    employment_type: "", career_level: "", source: "", job_url: "", salary_min: null, salary_max: null, salary_currency: "EUR",
    status: "draft", sort_order: id, priority: 2, match_score: null, applied_on: null, deadline: null, contact_name: "",
    contact_email: "", archived: false, created_at: `2026-01-0${id}T00:00:00Z`, updated_at: `2026-01-0${id}T00:00:00Z`,
    has_job_description: false, open_tasks: 0, total_tasks: 0, notes_count: 0, documents_count: 0, next_appointment: null, status_changed_at: null, reached_interview: false, reached_second_interview: false,
    ...extra,
  };
}

describe("applyFilter", () => {
  const apps = [
    app(1, { company_name: "Arvato", position: "Process Analyst", match_score: 82, priority: 1, remote_type: "hybrid" }),
    app(2, { company_name: "Bertelsmann", position: "Consultant", match_score: 55, status: "applied" }),
    app(3, { company_name: "Miele", position: "Werkstudent Digitalisierung", location: "Gütersloh" }),
  ];

  it("sucht diakritik- und groß/klein-unabhängig über mehrere Begriffe", () => {
    expect(applyFilter(apps, { ...DEFAULT_FILTER, search: "gutersloh miele" }).map((a) => a.id)).toEqual([3]);
    expect(applyFilter(apps, { ...DEFAULT_FILTER, search: "ANALYST" }).map((a) => a.id)).toEqual([1]);
  });

  it("filtert nach Priorität, Remote-Typ, Matching und Status", () => {
    expect(applyFilter(apps, { ...DEFAULT_FILTER, priority: "1" }).map((a) => a.id)).toEqual([1]);
    expect(applyFilter(apps, { ...DEFAULT_FILTER, remote: "hybrid" }).map((a) => a.id)).toEqual([1]);
    expect(applyFilter(apps, { ...DEFAULT_FILTER, minMatch: 60 }).map((a) => a.id)).toEqual([1]);
    expect(applyFilter(apps, { ...DEFAULT_FILTER, statuses: ["applied"] }).map((a) => a.id)).toEqual([2]);
  });

  it("sortiert nach Matching mit fehlenden Werten am Ende", () => {
    expect(applyFilter(apps, { ...DEFAULT_FILTER, sort: "match" }).map((a) => a.id)).toEqual([1, 2, 3]);
    expect(applyFilter(apps, { ...DEFAULT_FILTER, sort: "company" }).map((a) => a.company_name)).toEqual(["Arvato", "Bertelsmann", "Miele"]);
  });

  it("gruppiert nach Status in Board-Reihenfolge", () => {
    const g = groupByStatus(applyFilter(apps, DEFAULT_FILTER));
    expect(g.draft).toEqual([1, 3]);
    expect(g.applied).toEqual([2]);
    expect(g.offer).toEqual([]);
  });
});
