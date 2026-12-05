import type { ApplicationOverview, RemoteType, Status } from "@/lib/types";
import { STATUS_ORDER } from "@/lib/domain/status";
import { t } from "@/lib/i18n";

export type SortKey = "manual" | "updated" | "created" | "company" | "match" | "deadline" | "applied";

export interface AppFilter {
  search: string;
  priority: "all" | "1" | "2" | "3";
  remote: "all" | RemoteType;
  minMatch: number;
  statuses: Status[];
  sort: SortKey;
}

export const DEFAULT_FILTER: AppFilter = { search: "", priority: "all", remote: "all", minMatch: 0, statuses: [], sort: "manual" };

export const SORT_LABELS: Record<SortKey, string> = {
  get manual() { return t("Manuell (Board)"); },
  get updated() { return t("Zuletzt geändert"); },
  get created() { return t("Neueste zuerst"); },
  get applied() { return t("Bewerbungsdatum"); },
  get company() { return t("Unternehmen A–Z"); },
  get match() { return t("Matching absteigend"); },
  get deadline() { return t("Frist aufsteigend"); },
};

export function isFiltered(f: AppFilter) {
  return f.search.trim() !== "" || f.priority !== "all" || f.remote !== "all" || f.minMatch > 0 || f.statuses.length > 0;
}

function normalize(s: string) {
  return s.toLocaleLowerCase("de").normalize("NFD").replace(/\p{Diacritic}/gu, "");
}

export function applyFilter(apps: ApplicationOverview[], f: AppFilter): ApplicationOverview[] {
  const terms = normalize(f.search).split(/\s+/).filter(Boolean);
  const out = apps.filter((a) => {
    if (f.priority !== "all" && a.priority !== Number(f.priority)) return false;
    if (f.remote !== "all" && a.remote_type !== f.remote) return false;
    if (f.minMatch > 0 && (a.match_score ?? -1) < f.minMatch) return false;
    if (f.statuses.length && !f.statuses.includes(a.status)) return false;
    if (terms.length) {
      const hay = normalize([a.company_name, a.position, a.location, a.source, a.contact_name, a.employment_type].join(" "));
      if (!terms.every((term) => hay.includes(term))) return false;
    }
    return true;
  });
  return sortApps(out, f.sort);
}

const cmpNullLast = (a: string | number | null, b: string | number | null, dir = 1) => {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  return (a < b ? -1 : a > b ? 1 : 0) * dir;
};

export function sortApps(apps: ApplicationOverview[], key: SortKey): ApplicationOverview[] {
  const list = [...apps];
  switch (key) {
    case "manual":
      return list.sort((a, b) => STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status) || a.sort_order - b.sort_order || a.id - b.id);
    case "updated":
      return list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    case "created":
      return list.sort((a, b) => b.created_at.localeCompare(a.created_at) || b.id - a.id);
    case "applied":
      return list.sort((a, b) => cmpNullLast(a.applied_on, b.applied_on, -1));
    case "company":
      return list.sort((a, b) => a.company_name.localeCompare(b.company_name, "de") || a.position.localeCompare(b.position, "de"));
    case "match":
      return list.sort((a, b) => cmpNullLast(a.match_score, b.match_score, -1));
    case "deadline":
      return list.sort((a, b) => cmpNullLast(a.deadline, b.deadline));
  }
}

export function groupByStatus(apps: ApplicationOverview[]): Record<Status, number[]> {
  const out = Object.fromEntries(STATUS_ORDER.map((s) => [s, [] as number[]])) as Record<Status, number[]>;
  for (const a of apps) out[a.status].push(a.id);
  return out;
}
