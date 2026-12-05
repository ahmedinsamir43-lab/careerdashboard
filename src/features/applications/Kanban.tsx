import {
  DndContext, DragOverlay, KeyboardSensor, PointerSensor, closestCorners, useDroppable, useSensor, useSensors,
  type DragEndEvent, type DragOverEvent, type DragStartEvent, type UniqueIdentifier,
} from "@dnd-kit/core";
import { SortableContext, arrayMove, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Plus } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { ApplicationOverview, Status } from "@/lib/types";
import { STATUSES } from "@/lib/domain/status";
import { api } from "@/lib/api";
import { mutate, useApp } from "@/store";
import { cn } from "@/components/ui";
import { ApplicationCard } from "./ApplicationCard";
import { groupByStatus } from "./filter";
import { t } from "@/lib/i18n";

const colId = (s: Status) => `col:${s}`;
const itemId = (id: number) => `app:${id}`;
const parseItem = (id: UniqueIdentifier) => Number(String(id).slice(4));

function SortableCard({ app }: { app: ApplicationOverview }) {
  const openDetail = useApp((s) => s.openDetail);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: itemId(app.id) });
  return (
    <div ref={setNodeRef} style={{ transform: CSS.Translate.toString(transform), transition }}
      className={cn(isDragging && "opacity-30")} {...attributes} {...listeners}
      aria-label={t("{position} bei {company}", { position: app.position, company: app.company_name })}>
      <ApplicationCard app={app} onOpen={() => openDetail(app.id)} />
    </div>
  );
}

function Column({ status, ids, apps, onAdd }: { status: (typeof STATUSES)[number]; ids: number[]; apps: Map<number, ApplicationOverview>; onAdd?: () => void }) {
  const { setNodeRef, isOver } = useDroppable({ id: colId(status.id) });
  return (
    <section className={cn("flex w-[288px] shrink-0 flex-col rounded-2xl bg-column/80 transition-colors", isOver && "bg-column ring-1 ring-primary/40")} aria-label={status.label}>
      <header className="flex items-center gap-2 px-3.5 pt-3.5 pb-2.5">
        <span className="size-2 rounded-full" style={{ background: status.color }} />
        <h2 className="text-[0.857rem] font-semibold">{status.label}</h2>
        <span className="rounded-md bg-hover px-1.5 text-[0.75rem] text-muted tabular-nums">{ids.length}</span>
        <span className="flex-1" />
        {onAdd && (
          <button type="button" onClick={onAdd} className="rounded-md p-1 text-subtle hover:bg-hover hover:text-fg" aria-label={t("Bewerbung in {status} anlegen", { status: status.label })}>
            <Plus className="size-4" />
          </button>
        )}
      </header>
      <div ref={setNodeRef} className="flex min-h-24 flex-1 flex-col gap-2 overflow-y-auto px-2.5 pb-3">
        <SortableContext items={ids.map(itemId)} strategy={verticalListSortingStrategy}>
          {ids.map((id) => {
            const app = apps.get(id);
            return app ? <SortableCard key={id} app={app} /> : null;
          })}
        </SortableContext>
        {ids.length === 0 && (
          <div className="grid flex-1 place-items-center rounded-xl border border-dashed border-line-strong/70 py-6 text-[0.75rem] text-subtle">{t("Hierher ziehen")}</div>
        )}
      </div>
    </section>
  );
}

/**
 * Kanban-Board. Reihenfolge innerhalb einer Spalte ist nur in der manuellen Sortierung ohne
 * Filter änderbar (sonst wären ausgeblendete Karten betroffen); Statuswechsel gehen immer.
 */
export function Kanban({ apps, reorderable, onCreate }: { apps: ApplicationOverview[]; reorderable: boolean; onCreate: (s: Status) => void }) {
  const byId = useMemo(() => new Map(apps.map((a) => [a.id, a])), [apps]);
  const [cols, setCols] = useState(() => groupByStatus(apps));
  const [active, setActive] = useState<number | null>(null);
  useEffect(() => setCols(groupByStatus(apps)), [apps]);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
    // Enter öffnet die Karte; Aufnehmen/Ablegen per Leertaste
    useSensor(KeyboardSensor, {
      coordinateGetter: sortableKeyboardCoordinates,
      keyboardCodes: { start: ["Space"], cancel: ["Escape"], end: ["Space"] },
    }),
  );

  const findCol = (id: UniqueIdentifier): Status | null => {
    const s = String(id);
    if (s.startsWith("col:")) return s.slice(4) as Status;
    const n = parseItem(id);
    return (Object.keys(cols) as Status[]).find((k) => cols[k].includes(n)) ?? null;
  };

  const onDragStart = (e: DragStartEvent) => setActive(parseItem(e.active.id));

  const onDragOver = ({ active, over }: DragOverEvent) => {
    if (!over) return;
    const from = findCol(active.id);
    const to = findCol(over.id);
    if (!from || !to || from === to) return;
    setCols((prev) => {
      const id = parseItem(active.id);
      const target = prev[to].filter((x) => x !== id);
      const overIdx = String(over.id).startsWith("app:") ? target.indexOf(parseItem(over.id)) : -1;
      target.splice(overIdx >= 0 ? overIdx : target.length, 0, id);
      return { ...prev, [from]: prev[from].filter((x) => x !== id), [to]: target };
    });
  };

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    setActive(null);
    const id = parseItem(active.id);
    const original = byId.get(id);
    const to = over ? findCol(over.id) : null;
    if (!original || !to) {
      setCols(groupByStatus(apps));
      return;
    }
    let column = cols[to];
    if (over && String(over.id).startsWith("app:")) {
      const oldIdx = column.indexOf(id);
      const newIdx = column.indexOf(parseItem(over.id));
      if (oldIdx >= 0 && newIdx >= 0 && oldIdx !== newIdx) column = arrayMove(column, oldIdx, newIdx);
    }
    const statusChanged = original.status !== to;
    const before = groupByStatus(apps)[to];
    const orderChanged = column.join() !== before.join();
    if (!statusChanged && (!orderChanged || !reorderable)) {
      setCols(groupByStatus(apps));
      return;
    }
    setCols((prev) => ({ ...prev, [to]: column }));
    const label = STATUSES.find((s) => s.id === to)!.label;
    void mutate(
      () => api.applicationMove(id, to, reorderable ? column : []),
      statusChanged ? t("„{position}“ → {status}", { position: original.position, status: label }) : undefined,
    ).then((r) => r === undefined && setCols(groupByStatus(apps)));
  };

  const activeApp = active != null ? byId.get(active) : undefined;

  return (
    <DndContext sensors={sensors} collisionDetection={closestCorners} onDragStart={onDragStart} onDragOver={onDragOver} onDragEnd={onDragEnd}
      onDragCancel={() => { setActive(null); setCols(groupByStatus(apps)); }}
      accessibility={{
        screenReaderInstructions: { draggable: t("Leertaste zum Aufnehmen, Pfeiltasten zum Verschieben, Leertaste zum Ablegen, Escape zum Abbrechen.") },
      }}>
      <div className="flex h-full gap-3 overflow-x-auto px-7 pb-5">
        {STATUSES.map((s) => (
          <Column key={s.id} status={s} ids={cols[s.id]} apps={byId} onAdd={s.id === "draft" || s.id === "applied" ? () => onCreate(s.id) : undefined} />
        ))}
      </div>
      <DragOverlay dropAnimation={{ duration: 180, easing: "cubic-bezier(0.2,0.8,0.2,1)" }}>
        {activeApp ? <ApplicationCard app={activeApp} dragging /> : null}
      </DragOverlay>
    </DndContext>
  );
}
