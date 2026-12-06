import { Archive, ArrowUpDown, Filter, List, Search, SquareKanban, X, Briefcase, Zap, FileSpreadsheet } from "lucide-react";
import { useMemo, useState } from "react";
import type { ApplicationOverview } from "@/lib/types";
import { api } from "@/lib/api";
import { PRIORITY_LABELS, REMOTE_LABELS, STATUSES, statusMeta } from "@/lib/domain/status";
import { fmtDate, fmtDateTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { useApp } from "@/store";
import { Topbar } from "@/components/layout";
import { Badge, Button, EmptyState, Input, Menu, MenuContent, MenuTrigger, Select, Spinner, Switch, Tabs, cn } from "@/components/ui";
import * as RMenu from "@radix-ui/react-dropdown-menu";
import { Kanban } from "./Kanban";
import { applyFilter, DEFAULT_FILTER, isFiltered, SORT_LABELS, type AppFilter, type SortKey } from "./filter";
import { CompanyAvatar, MatchBadge } from "./ApplicationCard";
import { t } from "@/lib/i18n";
import { QuickView } from "./QuickView";
import { ExcelImportDialog } from "./ExcelImport";

export function ApplicationsPage() {
  const [view, setView] = useState<"board" | "list" | "quick">(() => (localStorage.getItem("careeros.apps.view") as "board" | "list" | "quick") || "quick");
  const [excelOpen, setExcelOpen] = useState(false);
  const changeView = (v: "board" | "list" | "quick") => { setView(v); localStorage.setItem("careeros.apps.view", v); };
  const [showArchived, setShowArchived] = useState(false);
  const [filter, setFilter] = useState<AppFilter>(DEFAULT_FILTER);
  const setNew = useApp((s) => s.setNewApplicationOpen);
  const { data: apps, error } = useData(() => api.applicationOverview(showArchived), [showArchived]);

  const visible = useMemo(() => applyFilter(apps ?? [], filter), [apps, filter]);
  const filtered = isFiltered(filter);
  const reorderable = !filtered && filter.sort === "manual" && !showArchived;

  return (
    <div className="flex h-full flex-col">
      <Topbar title="Applications" subtitle={apps ? `${t("{n} von {total} Bewerbungen", { n: visible.length, total: apps.length })}${showArchived ? t(" (inkl. Archiv)") : ""}` : t("Lade …")} />
      <div className="flex flex-wrap items-center gap-2.5 px-7 py-4">
        <div className="relative w-72">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-subtle" />
          <Input value={filter.search} onChange={(e) => setFilter({ ...filter, search: e.target.value })} placeholder={t("Unternehmen, Stelle, Ort suchen …")} className="pl-9" aria-label={t("Suche")} />
        </div>
        <FilterMenu filter={filter} setFilter={setFilter} />
        <div className="flex items-center gap-1.5">
          <ArrowUpDown className="size-4 text-subtle" />
          <Select value={filter.sort} onChange={(e) => setFilter({ ...filter, sort: e.target.value as SortKey })} className="h-8 w-48 text-[0.857rem]" aria-label={t("Sortierung")}>
            {Object.entries(SORT_LABELS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        </div>
        {filtered && (
          <Button variant="ghost" size="sm" onClick={() => setFilter({ ...DEFAULT_FILTER, sort: filter.sort })}><X className="size-3.5" /> {t("Filter zurücksetzen")}</Button>
        )}
        <span className="flex-1" />
        <label className="flex items-center gap-2 text-[0.857rem] text-muted">
          <Archive className="size-4" /> {t("Archiv")}
          <Switch checked={showArchived} onChange={setShowArchived} label={t("Archivierte anzeigen")} />
        </label>
        <Button size="sm" onClick={() => setExcelOpen(true)} data-testid="excel-import"><FileSpreadsheet className="size-4" /> {t("Excel übernehmen")}</Button>
        <Tabs value={view} onChange={changeView} items={[
          { id: "quick", label: <><Zap className="size-4" /> {t("Schnell")}</> },
          { id: "board", label: <><SquareKanban className="size-4" /> {t("Board")}</> },
          { id: "list", label: <><List className="size-4" /> {t("Liste")}</> },
        ]} />
      </div>
      {view === "board" && !reorderable && apps && apps.length > 0 && (
        <p className="-mt-2 px-7 pb-2 text-[0.75rem] text-subtle">{t("Hinweis: Bei aktiver Suche, Filter, Sortierung oder Archivansicht können Karten nur zwischen Spalten verschoben werden.")}</p>
      )}
      <div className="min-h-0 flex-1">
        {error && <p className="px-7 text-danger">{error}</p>}
        {!apps && !error && <div className="grid h-40 place-items-center"><Spinner /></div>}
        {apps && apps.length === 0 && !showArchived && (
          <EmptyState icon={<Briefcase className="size-6" />} title={t("Noch keine Bewerbungen")} action={<div className="flex gap-2"><Button variant="primary" onClick={() => setExcelOpen(true)}><FileSpreadsheet className="size-4" />{t("Excel-Übersicht übernehmen")}</Button><Button onClick={() => setNew(true)}>{t("Erste Bewerbung anlegen")}</Button></div>}>
            {t("Lege Bewerbungen an und verfolge sie per Drag-and-drop von „Entwurf“ bis „Zusage“. Jeder Statuswechsel wird im Verlauf protokolliert.")}
          </EmptyState>
        )}
        {apps && apps.length > 0 && view === "board" && <Kanban apps={visible} reorderable={reorderable} onCreate={(s) => setNew(true, s)} />}
        {apps && apps.length > 0 && view === "list" && <ListView apps={visible} />}
        {apps && apps.length > 0 && view === "quick" && <QuickView apps={visible} />}
      </div>
      <ExcelImportDialog open={excelOpen} onClose={() => setExcelOpen(false)} />
    </div>
  );
}

function FilterMenu({ filter, setFilter }: { filter: AppFilter; setFilter: (f: AppFilter) => void }) {
  const count = (filter.priority !== "all" ? 1 : 0) + (filter.remote !== "all" ? 1 : 0) + (filter.minMatch > 0 ? 1 : 0) + filter.statuses.length;
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" className={cn(count > 0 && "border-primary/50 text-primary")}><Filter className="size-3.5" /> {t("Filter")} {count > 0 && <Badge color="var(--c-primary)">{count}</Badge>}</Button>
      </MenuTrigger>
      <MenuContent align="start">
        <div className="w-72 space-y-3 p-2.5" onKeyDown={(e) => e.stopPropagation()}>
          <label className="block space-y-1 text-[0.786rem] text-muted">
            {t("Priorität")}
            <Select value={filter.priority} onChange={(e) => setFilter({ ...filter, priority: e.target.value as AppFilter["priority"] })} className="h-8">
              <option value="all">{t("Alle")}</option>
              {[1, 2, 3].map((p) => <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>)}
            </Select>
          </label>
          <label className="block space-y-1 text-[0.786rem] text-muted">
            {t("Arbeitsmodell")}
            <Select value={filter.remote} onChange={(e) => setFilter({ ...filter, remote: e.target.value as AppFilter["remote"] })} className="h-8">
              <option value="all">{t("Alle")}</option>
              {Object.entries(REMOTE_LABELS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </Select>
          </label>
          <label className="block space-y-1 text-[0.786rem] text-muted">
            {t("Mindest-Matching:")} <b className="text-fg">{filter.minMatch} %</b>
            <input type="range" min={0} max={100} step={5} value={filter.minMatch} onChange={(e) => setFilter({ ...filter, minMatch: Number(e.target.value) })} className="w-full accent-[var(--c-primary)]" />
          </label>
          <div className="space-y-1 text-[0.786rem] text-muted">
            {t("Status")}
            <div className="flex flex-wrap gap-1.5">
              {STATUSES.map((s) => {
                const on = filter.statuses.includes(s.id);
                return (
                  <RMenu.Item key={s.id} onSelect={(e) => { e.preventDefault(); setFilter({ ...filter, statuses: on ? filter.statuses.filter((x) => x !== s.id) : [...filter.statuses, s.id] }); }}
                    className={cn("cursor-default rounded-md border px-2 py-0.5 text-[0.75rem] outline-none data-[highlighted]:ring-1 data-[highlighted]:ring-primary/50", on ? "border-transparent" : "border-line text-muted")}
                    style={on ? { background: `color-mix(in srgb, ${s.color} 20%, transparent)`, color: s.color } : undefined}>
                    {s.label}
                  </RMenu.Item>
                );
              })}
            </div>
          </div>
        </div>
      </MenuContent>
    </Menu>
  );
}

function ListView({ apps }: { apps: ApplicationOverview[] }) {
  const openDetail = useApp((s) => s.openDetail);
  if (apps.length === 0) return <EmptyState title={t("Keine Treffer")}>{t("Passe Suche oder Filter an.")}</EmptyState>;
  return (
    <div className="h-full overflow-auto px-7 pb-6">
      <table className="w-full border-separate border-spacing-0 text-[0.857rem]">
        <thead className="sticky top-0 z-10 bg-bg text-left text-[0.75rem] text-subtle">
          <tr>
            {[t("Stelle / Unternehmen"), t("Status"), t("Standort"), t("Matching"), t("Beworben"), t("Frist"), t("Nächster Termin"), t("Aufgaben")].map((h) => (
              <th key={h} className="border-b border-line px-3 py-2 font-medium">{h}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {apps.map((a) => {
            const meta = statusMeta(a.status);
            return (
              <tr key={a.id} onClick={() => openDetail(a.id)} className={cn("cursor-pointer hover:bg-hover", a.archived && "opacity-60")}>
                <td className="border-b border-line px-3 py-2.5">
                  <div className="flex items-center gap-2.5">
                    <CompanyAvatar name={a.company_name} size={30} />
                    <div className="min-w-0">
                      <div className="truncate font-medium">{a.position}</div>
                      <div className="truncate text-[0.75rem] text-muted">{a.company_name}</div>
                    </div>
                  </div>
                </td>
                <td className="border-b border-line px-3"><Badge color={meta.color}>{meta.label}</Badge></td>
                <td className="border-b border-line px-3 text-muted">{a.location || "–"}{a.remote_type !== "onsite" && <span className="text-subtle"> · {REMOTE_LABELS[a.remote_type]}</span>}</td>
                <td className="border-b border-line px-3">{a.match_score != null ? <MatchBadge score={a.match_score} /> : <span className="text-subtle">–</span>}</td>
                <td className="border-b border-line px-3 text-muted tabular-nums">{fmtDate(a.applied_on)}</td>
                <td className="border-b border-line px-3 text-muted tabular-nums">{fmtDate(a.deadline)}</td>
                <td className="border-b border-line px-3 text-muted tabular-nums">{a.next_appointment ? fmtDateTime(a.next_appointment) : "–"}</td>
                <td className="border-b border-line px-3 text-muted tabular-nums">{a.total_tasks ? `${a.total_tasks - a.open_tasks}/${a.total_tasks}` : "–"}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
