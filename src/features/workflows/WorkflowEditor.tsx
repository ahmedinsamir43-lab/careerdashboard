/**
 * Grafischer Workflow-Editor (W1): Knoten per Drag-and-drop oder Klick aus der Palette, Verbindungen
 * per Ziehen oder über den Inspektor (tastaturbedienbar), Zoom/Minimap, Einstellungen aus dem
 * Katalog, Live-Validierung durch das Backend. Nur gültige Graphen werden gespeichert.
 */
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type DragEvent } from "react";
import {
  Background, Controls, Handle, MarkerType, MiniMap, Position, ReactFlow, ReactFlowProvider, useEdgesState, useNodesState, useReactFlow,
  type Connection, type Edge, type Node, type NodeProps,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { ArrowLeft, CircleAlert, CircleCheck, Link2, Save, Search, Sparkles, Trash2, TriangleAlert, X } from "lucide-react";
import { api, errorMessage } from "@/lib/api";
import type { WfCatalog, WfField, WfGraph, WfNode, WfNodeType, WfValidation, WorkflowRow } from "@/lib/types";
import { mutate, useApp } from "@/store";
import { Badge, Button, Field, Input, LabeledSwitch, Select, Textarea, Tooltip, cn } from "@/components/ui";
import { CATEGORIES, REF_LABEL, branchLabel, categoryColor, connectionProblem, defaultConfig, edgeId, isPlanned, newNodeId, nextPosition, toGraph } from "./wf";

type FData = { node: WfNode };
type FNode = Node<FData, "wf">;
type FEdge = Edge;

const DND_TYPE = "application/x-careeros-node";
const TypesCtx = createContext<Map<string, WfNodeType>>(new Map());

const toFlowNode = (n: WfNode): FNode => ({ id: n.id, type: "wf", position: { x: n.x ?? 0, y: n.y ?? 0 }, data: { node: n } });
const toFlowEdge = (e: { source: string; target: string; branch?: string }): FEdge => ({
  id: edgeId(e), source: e.source, target: e.target, sourceHandle: e.branch || null, type: "smoothstep",
  label: branchLabel(e.branch) || undefined, markerEnd: { type: MarkerType.ArrowClosed },
});

const START: WfGraph = { nodes: [{ id: "trigger", type: "trigger.manual", x: 0, y: 0 }], edges: [] };

export function WorkflowEditor(props: { workflow: WorkflowRow | null; catalog: WfCatalog; onClose: () => void }) {
  const types = useMemo(() => new Map(props.catalog.nodes.map((t) => [t.key, t])), [props.catalog]);
  return (
    <TypesCtx.Provider value={types}>
      <ReactFlowProvider>
        <EditorInner {...props} types={types} />
      </ReactFlowProvider>
    </TypesCtx.Provider>
  );
}

function EditorInner({ workflow, catalog, onClose, types }: { workflow: WorkflowRow | null; catalog: WfCatalog; onClose: () => void; types: Map<string, WfNodeType> }) {
  const initial = workflow?.graph?.nodes.length ? workflow.graph : START;
  const [nodes, setNodes, onNodesChange] = useNodesState<FNode>(initial.nodes.map(toFlowNode));
  const [edges, setEdges, onEdgesChange] = useEdgesState<FEdge>(initial.edges.map(toFlowEdge));
  const [name, setName] = useState(workflow?.name ?? "Neuer Workflow");
  const [description, setDescription] = useState(workflow?.description ?? "");
  const [savedId, setSavedId] = useState<number | null>(workflow?.id ?? null);
  const [selected, setSelected] = useState<string | null>(null);
  const [validation, setValidation] = useState<WfValidation | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);
  const toast = useApp((s) => s.toast);
  const { screenToFlowPosition } = useReactFlow();

  const graph = useMemo(() => toGraph(nodes, edges), [nodes, edges]);
  const key = JSON.stringify([name.trim(), description, graph]);
  const [savedKey, setSavedKey] = useState(() => (workflow ? key : ""));
  const dirty = key !== savedKey;
  const hasTrigger = graph.nodes.some((n) => types.get(n.type)?.category === "trigger");

  // Live-Validierung (verzögert, nur bei geändertem Graphen)
  const graphKey = JSON.stringify(graph);
  useEffect(() => {
    const t = setTimeout(() => {
      api.workflowValidate(JSON.parse(graphKey) as WfGraph).then(setValidation, (e) => setValidation({ ok: false, errors: [errorMessage(e)], warnings: [] }));
    }, 350);
    return () => clearTimeout(t);
  }, [graphKey]);

  useEffect(() => {
    if (selected && !nodes.some((n) => n.id === selected)) setSelected(null);
  }, [nodes, selected]);

  const addNode = useCallback(
    (typeKey: string, position?: { x: number; y: number }) => {
      const t = types.get(typeKey);
      if (!t || isPlanned(t)) return;
      if (t.category === "trigger" && hasTrigger) {
        toast("error", "Ein Workflow hat genau einen Auslöser – entfernen Sie zuerst den vorhandenen.");
        return;
      }
      if (graph.nodes.length >= catalog.max_nodes) {
        toast("error", `Höchstens ${catalog.max_nodes} Knoten je Workflow`);
        return;
      }
      const id = newNodeId(typeKey, graph.nodes.map((n) => n.id));
      const node: WfNode = { id, type: typeKey, config: defaultConfig(t) };
      const pos = position ?? nextPosition(graph.nodes);
      setNodes((ns) => [...ns.map((n) => ({ ...n, selected: false })), { ...toFlowNode({ ...node, ...pos }), selected: true }]);
      setSelected(id);
    },
    [types, hasTrigger, graph.nodes, catalog.max_nodes, setNodes, toast],
  );

  const connect = useCallback(
    (c: { source: string; target: string; branch: string }) => {
      const problem = connectionProblem(graph, types, c);
      if (problem) {
        toast("error", problem);
        return false;
      }
      setEdges((es) => [...es, toFlowEdge(c)]);
      return true;
    },
    [graph, types, setEdges, toast],
  );

  const updateNode = useCallback(
    (id: string, patch: Partial<WfNode>) => setNodes((ns) => ns.map((n) => (n.id === id ? { ...n, data: { node: { ...n.data.node, ...patch } } } : n))),
    [setNodes],
  );

  const removeNode = (id: string) => {
    setNodes((ns) => ns.filter((n) => n.id !== id));
    setEdges((es) => es.filter((e) => e.source !== id && e.target !== id));
  };

  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    const typeKey = e.dataTransfer.getData(DND_TYPE);
    if (typeKey) addNode(typeKey, screenToFlowPosition({ x: e.clientX - 110, y: e.clientY - 30 }));
  };

  const save = async () => {
    if (!name.trim()) {
      toast("error", "Bitte einen Namen angeben");
      return;
    }
    setSaving(true);
    const r = await mutate(() => api.workflowSave(savedId, name.trim(), description, graph), "Workflow gespeichert");
    setSaving(false);
    if (r) {
      setSavedId(r.id);
      setSavedKey(key);
    }
  };

  const close = () => {
    if (dirty && !confirmClose) {
      setConfirmClose(true);
      setTimeout(() => setConfirmClose(false), 3000);
      return;
    }
    onClose();
  };

  const sel = nodes.find((n) => n.id === selected)?.data.node ?? null;
  const problems = validation ? validation.errors.length : 0;

  return (
    <div className="flex h-full flex-col" data-testid="wf-editor">
      <div className="flex items-center gap-3 border-b border-line px-4 py-2.5">
        <Button variant="ghost" size="sm" onClick={close}>{confirmClose ? <>Änderungen verwerfen?</> : <><ArrowLeft className="size-4" />Zurück</>}</Button>
        <Input className="max-w-sm font-medium" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} aria-label="Name des Workflows" />
        {workflow?.builtin_key && <Badge>Vorlage</Badge>}
        <div className="flex-1" />
        {validation && (
          <span className={cn("flex items-center gap-1.5 text-[0.786rem]", validation.ok ? "text-success" : "text-danger")} data-testid="wf-validation-state">
            {validation.ok ? <><CircleCheck className="size-4" />gültig</> : <><CircleAlert className="size-4" />{problems} {problems === 1 ? "Problem" : "Probleme"}</>}
          </span>
        )}
        {dirty && <span className="text-[0.714rem] text-subtle">ungespeichert</span>}
        <Button onClick={() => void save()} disabled={saving || !validation?.ok || !dirty}><Save className="size-4" />Speichern</Button>
      </div>
      <div className="grid min-h-0 flex-1 grid-cols-[230px_1fr_340px]">
        <Palette catalog={catalog} hasTrigger={hasTrigger} onAdd={(k) => addNode(k)} />
        <div className="relative min-h-0" onDragOver={(e) => { e.preventDefault(); e.dataTransfer.dropEffect = "move"; }} onDrop={onDrop}>
          <ReactFlow<FNode, FEdge>
            nodes={nodes}
            edges={edges}
            nodeTypes={NODE_TYPES}
            onNodesChange={onNodesChange}
            onEdgesChange={onEdgesChange}
            onConnect={(c: Connection) => void connect({ source: c.source, target: c.target, branch: c.sourceHandle ?? "" })}
            isValidConnection={(c) => connectionProblem(graph, types, { source: c.source, target: c.target, branch: c.sourceHandle ?? "" }) === null}
            onNodeClick={(_, n) => setSelected(n.id)}
            onPaneClick={() => setSelected(null)}
            deleteKeyCode={["Delete", "Backspace"]}
            fitView
            fitViewOptions={{ padding: 0.25, maxZoom: 1 }}
            minZoom={0.25}
            maxZoom={1.75}
            snapToGrid
            snapGrid={[10, 10]}
            defaultEdgeOptions={{ type: "smoothstep" }}
          >
            <Background gap={20} />
            <Controls showInteractive={false} />
            <MiniMap pannable zoomable nodeColor={(n) => categoryColor(types.get((n.data as FData).node.type)?.category)} />
          </ReactFlow>
        </div>
        <aside className="min-h-0 overflow-y-auto border-l border-line bg-nav p-4" aria-label="Eigenschaften">
          {sel ? (
            <NodeInspector
              key={sel.id}
              node={sel}
              graph={graph}
              catalog={catalog}
              onChange={(p) => updateNode(sel.id, p)}
              onRemove={() => removeNode(sel.id)}
              onConnect={(target, branch) => connect({ source: sel.id, target, branch })}
              onDisconnect={(target, branch) => setEdges((es) => es.filter((e) => edgeId({ source: e.source, target: e.target, branch: e.sourceHandle }) !== edgeId({ source: sel.id, target, branch })))}
            />
          ) : null}
          {sel && (
            <div className="mt-5 border-t border-line pt-3">
              <ValidationList validation={validation} />
            </div>
          )}
          {sel ? null : (
            <WorkflowPanel description={description} setDescription={setDescription} validation={validation} catalog={catalog} builtin={!!workflow?.builtin_key} enabled={!!workflow?.enabled} />
          )}
        </aside>
      </div>
    </div>
  );
}

// ----------------------------------------------------------------------------- Palette

function Palette({ catalog, hasTrigger, onAdd }: { catalog: WfCatalog; hasTrigger: boolean; onAdd: (key: string) => void }) {
  const [q, setQ] = useState("");
  const match = (t: WfNodeType) => !q || `${t.name} ${t.description}`.toLowerCase().includes(q.toLowerCase());
  return (
    <aside className="min-h-0 overflow-y-auto border-r border-line bg-nav p-3" aria-label="Bausteine" data-testid="wf-palette">
      <div className="relative mb-3">
        <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-subtle" />
        <Input className="pl-8" placeholder="Baustein suchen" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Baustein suchen" />
      </div>
      {CATEGORIES.map((c) => {
        const items = catalog.nodes.filter((t) => t.category === c.key && match(t));
        if (!items.length) return null;
        return (
          <section key={c.key} className="mb-3">
            <h3 className="mb-1 flex items-center gap-1.5 px-1 text-[0.714rem] font-semibold tracking-wide text-subtle uppercase">
              <span className="size-2 rounded-full" style={{ background: c.color }} />{c.label}
            </h3>
            <ul className="space-y-0.5">
              {items.map((t) => {
                const planned = isPlanned(t);
                const blocked = planned || (t.category === "trigger" && hasTrigger);
                const btn = (
                  <button
                    type="button"
                    disabled={blocked}
                    draggable={!blocked}
                    onDragStart={(e) => {
                      e.dataTransfer.setData(DND_TYPE, t.key);
                      e.dataTransfer.effectAllowed = "move";
                    }}
                    onClick={() => onAdd(t.key)}
                    className={cn("flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[0.786rem] transition-colors", blocked ? "cursor-not-allowed opacity-45" : "cursor-grab hover:bg-hover")}
                    data-testid={`palette-${t.key}`}
                  >
                    <span className="min-w-0 flex-1 truncate">{t.name}</span>
                    {t.uses_ai && <Sparkles className="size-3 shrink-0 text-ai" aria-label="KI" />}
                    {planned && <span className="shrink-0 rounded bg-hover px-1 text-[0.643rem] text-subtle">P{t.phase}</span>}
                  </button>
                );
                return (
                  <li key={t.key}>
                    <Tooltip side="right" content={planned ? `Geplant für Phase ${t.phase}: ${t.description}` : blocked ? "Nur ein Auslöser je Workflow" : t.description}>
                      <span className="block">{btn}</span>
                    </Tooltip>
                  </li>
                );
              })}
            </ul>
          </section>
        );
      })}
      <p className="mt-2 px-1 text-[0.714rem] text-subtle">Ziehen Sie Bausteine auf die Fläche oder klicken Sie sie an. Verbinden: vom unteren Punkt eines Knotens zum oberen des nächsten.</p>
    </aside>
  );
}

// ----------------------------------------------------------------------------- Knoten

function summary(n: WfNode, t: WfNodeType | undefined): string {
  if (!t) return "";
  return t.fields
    .filter((f) => n.config?.[f.key] != null && n.config[f.key] !== "")
    .slice(0, 2)
    .map((f) => {
      const v = String(n.config![f.key]);
      const shown = f.options.length ? v.split(",").map((x) => f.options.find((o) => o[0] === x.trim())?.[1] ?? x).join(", ") : v;
      return `${f.label}: ${shown}`;
    })
    .join(" · ");
}

function WfNodeView({ data, selected }: NodeProps<FNode>) {
  const types = useContext(TypesCtx);
  const n = data.node;
  const t = types.get(n.type);
  const color = categoryColor(t?.category);
  const outputs = t?.outputs.length ? t.outputs : [""];
  const planned = isPlanned(t);
  return (
    <div
      className={cn("w-[220px] rounded-xl border bg-card shadow-sm", selected ? "border-primary ring-2 ring-primary/30" : "border-line-strong", planned && "border-dashed opacity-75")}
      style={{ borderTopColor: color, borderTopWidth: 3 }}
      data-testid={`wf-node-${n.id}`}
    >
      {t?.category !== "trigger" && <Handle type="target" position={Position.Top} />}
      <div className="px-3 py-2">
        <div className="flex items-center gap-1.5 text-[0.643rem] font-semibold tracking-wide uppercase" style={{ color }}>
          {CATEGORIES.find((c) => c.key === t?.category)?.label ?? "Unbekannt"}
          {t?.uses_ai && <Sparkles className="size-3 text-ai" />}
        </div>
        <div className="truncate text-[0.857rem] font-medium text-fg">{n.label || t?.name || n.type}</div>
        {summary(n, t) && <div className="mt-0.5 line-clamp-2 text-[0.714rem] text-muted">{summary(n, t)}</div>}
        {(planned || n.continue_on_error) && (
          <div className="mt-1 flex flex-wrap gap-1">
            {planned && <span className="rounded bg-hover px-1 text-[0.643rem] text-subtle">Phase {t?.phase} · wird übersprungen</span>}
            {n.continue_on_error && <span className="rounded bg-hover px-1 text-[0.643rem] text-subtle">weiter bei Fehler</span>}
          </div>
        )}
      </div>
      {outputs.length > 1 && (
        <div className="flex border-t border-line text-[0.643rem] text-subtle">
          {outputs.map((o) => <span key={o} className="flex-1 py-0.5 text-center">{branchLabel(o)}</span>)}
        </div>
      )}
      {outputs.map((o, i) => (
        <Handle key={o || "out"} type="source" position={Position.Bottom} id={o || undefined} style={outputs.length > 1 ? { left: `${((i + 0.5) / outputs.length) * 100}%` } : undefined} />
      ))}
    </div>
  );
}

const NODE_TYPES = { wf: WfNodeView };

// ----------------------------------------------------------------------------- Inspektor

function NodeInspector({ node, graph, catalog, onChange, onRemove, onConnect, onDisconnect }: {
  node: WfNode; graph: WfGraph; catalog: WfCatalog; onChange: (p: Partial<WfNode>) => void; onRemove: () => void;
  onConnect: (target: string, branch: string) => boolean; onDisconnect: (target: string, branch: string) => void;
}) {
  const types = useContext(TypesCtx);
  const t = types.get(node.type);
  const label = (id: string) => {
    const n = graph.nodes.find((x) => x.id === id);
    return n?.label || types.get(n?.type ?? "")?.name || id;
  };
  if (!t) return <p className="text-[0.857rem] text-danger">Unbekannter Knotentyp „{node.type}“</p>;
  const setField = (f: WfField, v: string) => {
    const config = { ...(node.config ?? {}) };
    if (v === "" && !f.required) delete config[f.key];
    else config[f.key] = v;
    onChange({ config });
  };
  const needs = t.needs ? t.needs.split("|").map((k) => REF_LABEL[k as keyof typeof REF_LABEL] ?? k).join(" oder ") : "";

  return (
    <div className="space-y-4" data-testid="wf-inspector">
      <div>
        <div className="flex items-center gap-2">
          <span className="size-2.5 rounded-full" style={{ background: categoryColor(t.category) }} />
          <h3 className="flex-1 text-[0.929rem] font-semibold">{t.name}</h3>
          <Button size="icon" variant="ghost" aria-label="Knoten entfernen" onClick={onRemove}><Trash2 className="size-4" /></Button>
        </div>
        <p className="mt-1 text-[0.786rem] text-muted">{t.description}</p>
        {isPlanned(t) && <p className="mt-1.5 text-[0.786rem] text-warning">Geplant für Phase {t.phase} – wird im Lauf übersprungen, der Ablauf geht weiter.</p>}
        {t.uses_ai && <p className="mt-1.5 text-[0.786rem] text-subtle">Läuft über die lokale KI-Warteschlange (nacheinander). Ohne erreichbares Ollama schlägt dieser Schritt fehl.</p>}
        {needs && <p className="mt-1.5 text-[0.786rem] text-subtle">Benötigt Bezug: {needs}</p>}
        <p className="mt-1 text-[0.714rem] text-subtle">Kennung: {node.id}</p>
      </div>

      <Field label="Bezeichnung (optional)">
        {(id) => <Input id={id} value={node.label ?? ""} maxLength={80} placeholder={t.name} onChange={(e) => onChange({ label: e.target.value })} />}
      </Field>

      {t.fields.map((f) => <ConfigField key={f.key} f={f} value={node.config?.[f.key]} onChange={(v) => setField(f, v)} />)}

      {t.category !== "trigger" && (
        <LabeledSwitch checked={!!node.continue_on_error} onChange={(v) => onChange({ continue_on_error: v || undefined })} label="Bei Fehler fortfahren" />
      )}

      <div className="border-t border-line pt-3">
        <h4 className="mb-2 flex items-center gap-1.5 text-[0.786rem] font-medium text-muted"><Link2 className="size-3.5" />Nachfolger</h4>
        {(t.outputs.length ? t.outputs : [""]).map((b) => {
          const outs = graph.edges.filter((e) => e.source === node.id && (e.branch ?? "") === b);
          const candidates = graph.nodes.filter((n) => n.id !== node.id && connectionProblemFor(graph, types, node.id, n.id, b) === null);
          return (
            <div key={b || "out"} className="mb-2">
              {b && <div className="mb-1 text-[0.714rem] text-subtle">Zweig „{branchLabel(b)}“</div>}
              <ul className="mb-1 space-y-0.5">
                {outs.map((e) => (
                  <li key={e.target} className="flex items-center gap-2 text-[0.786rem]">
                    <span className="min-w-0 flex-1 truncate">→ {label(e.target)}</span>
                    <Button size="icon" variant="ghost" aria-label={`Verbindung zu ${label(e.target)} entfernen`} onClick={() => onDisconnect(e.target, b)}><X className="size-3.5" /></Button>
                  </li>
                ))}
              </ul>
              {candidates.length > 0 && (
                <Select aria-label={b ? `Verbinden (${branchLabel(b)}) mit` : "Verbinden mit"} value="" onChange={(e) => e.target.value && onConnect(e.target.value, b)}>
                  <option value="">Verbinden mit …</option>
                  {candidates.map((n) => <option key={n.id} value={n.id}>{label(n.id)}</option>)}
                </Select>
              )}
            </div>
          );
        })}
      </div>
      <p className="text-[0.714rem] text-subtle">Platzhalter in Texten: {catalog.variables_help}</p>
    </div>
  );
}

const connectionProblemFor = (g: WfGraph, types: Map<string, WfNodeType>, source: string, target: string, branch: string) => connectionProblem(g, types, { source, target, branch });

function ConfigField({ f, value, onChange }: { f: WfField; value: string | number | boolean | undefined; onChange: (v: string) => void }) {
  const v = value == null ? "" : String(value);
  const label = f.required ? `${f.label} *` : f.label;
  const hint = f.help || undefined;
  if (f.kind === "multiselect") {
    const set = new Set(v.split(",").map((s) => s.trim()).filter(Boolean));
    return (
      <fieldset className="flex flex-col gap-1.5">
        <legend className="mb-1 text-[0.786rem] font-medium text-muted">{label}</legend>
        <div className="flex flex-wrap gap-1.5">
          {f.options.map(([k, l]) => (
            <label key={k} className={cn("flex cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 text-[0.75rem]", set.has(k) ? "border-primary bg-primary/12 text-fg" : "border-line text-muted")}>
              <input type="checkbox" className="sr-only" checked={set.has(k)} onChange={(e) => {
                const next = new Set(set);
                if (e.target.checked) next.add(k);
                else next.delete(k);
                onChange(f.options.map((o) => o[0]).filter((o) => next.has(o)).join(","));
              }} />
              {l}
            </label>
          ))}
        </div>
        {hint && <p className="text-[0.75rem] text-subtle">{hint}</p>}
      </fieldset>
    );
  }
  if (f.kind === "bool") return <LabeledSwitch checked={v === "true"} onChange={(b) => onChange(b ? "true" : "false")} label={f.label} />;
  return (
    <Field label={label} hint={hint}>
      {(id) =>
        f.kind === "select" ? (
          <Select id={id} value={v || f.default} onChange={(e) => onChange(e.target.value)}>
            {!f.required && <option value="">–</option>}
            {f.options.map(([k, l]) => <option key={k} value={k}>{l}</option>)}
          </Select>
        ) : f.kind === "textarea" ? (
          <Textarea id={id} rows={4} value={v} placeholder={f.default} onChange={(e) => onChange(e.target.value)} />
        ) : (
          <Input id={id} type={f.kind === "number" ? "number" : f.kind === "time" ? "time" : "text"} min={f.min ?? undefined} max={f.max ?? undefined} value={v} placeholder={f.default} onChange={(e) => onChange(e.target.value)} />
        )
      }
    </Field>
  );
}

function WorkflowPanel({ description, setDescription, validation, catalog, builtin, enabled }: {
  description: string; setDescription: (s: string) => void; validation: WfValidation | null; catalog: WfCatalog; builtin: boolean; enabled: boolean;
}) {
  return (
    <div className="space-y-4">
      <Field label="Beschreibung">
        {(id) => <Textarea id={id} rows={3} maxLength={1000} value={description} onChange={(e) => setDescription(e.target.value)} />}
      </Field>
      <ValidationList validation={validation} />
      <div className="space-y-1.5 text-[0.714rem] text-subtle">
        <p>Wählen Sie einen Knoten, um ihn einzustellen. Entfernen: Knoten oder Verbindung auswählen und Entf drücken.</p>
        {builtin && <p>Vorlage: Änderungen lassen sich in der Liste über „Auf Vorlage zurücksetzen“ rückgängig machen.</p>}
        {enabled && <p>Der Workflow ist aktiv. Gespeicherte Änderungen gelten für neue Läufe; laufende Läufe nutzen den Stand beim Start.</p>}
        <p>Höchstens {catalog.max_nodes} Knoten; keine Kreise (Schutz vor Endlosschleifen).</p>
      </div>
    </div>
  );
}

function ValidationList({ validation }: { validation: WfValidation | null }) {
  return (
    <div data-testid="wf-validation">
      <h4 className="mb-1.5 text-[0.786rem] font-medium text-muted">Prüfung</h4>
      {!validation ? (
        <p className="text-[0.786rem] text-subtle">wird geprüft …</p>
      ) : validation.ok && !validation.warnings.length ? (
        <p className="flex items-center gap-1.5 text-[0.786rem] text-success"><CircleCheck className="size-3.5" />Der Workflow ist gültig.</p>
      ) : (
        <ul className="space-y-1 text-[0.786rem]">
          {validation.errors.map((e) => <li key={e} className="flex items-start gap-1.5 text-danger"><CircleAlert className="mt-0.5 size-3.5 shrink-0" />{e}</li>)}
          {validation.warnings.map((w) => <li key={w} className="flex items-start gap-1.5 text-subtle"><TriangleAlert className="mt-0.5 size-3.5 shrink-0" />{w}</li>)}
        </ul>
      )}
    </div>
  );
}
