/**
 * Reine Hilfsfunktionen des Workflow Centers (ohne React): Darstellung von Kategorien/Status,
 * Verbindungsprüfung im Editor und Umwandlung zwischen gespeichertem Graphen und Editorzustand.
 * Die verbindliche Prüfung erfolgt in Rust (`workflow::graph::validate`); hier nur sofortige Rückmeldung.
 */
import type { WfCategory, WfGraph, WfNode, WfNodeType, WfRefType, WfRunStatus, WfStepStatus } from "@/lib/types";
import { getLang, t, tc } from "@/lib/i18n";

export const CATEGORIES: { key: WfCategory; label: string; color: string }[] = [
  { key: "trigger", get label() { return tc("wf", "Auslöser"); }, color: "var(--c-primary)" },
  { key: "agent", get label() { return t("KI-Agenten"); }, color: "var(--c-ai)" },
  { key: "condition", get label() { return t("Bedingungen"); }, color: "var(--c-warning)" },
  { key: "data", get label() { return t("Datenverarbeitung"); }, color: "var(--c-muted)" },
  { key: "approval", get label() { return t("Freigaben"); }, color: "var(--c-success)" },
  { key: "integration", get label() { return t("Integrationen"); }, color: "var(--c-subtle)" },
  { key: "action", get label() { return t("Aktionen"); }, color: "var(--c-primary-hover)" },
];
export const categoryColor = (c: WfCategory | undefined) => CATEGORIES.find((x) => x.key === c)?.color ?? "var(--c-subtle)";

export const RUN_STATUS: Record<WfRunStatus, { label: string; color: string }> = {
  queued: { get label() { return t("wartet auf Start"); }, color: "var(--c-subtle)" },
  running: { get label() { return t("läuft"); }, color: "var(--c-primary)" },
  waiting: { get label() { return tc("wf", "wartet"); }, color: "var(--c-warning)" },
  ok: { get label() { return t("erfolgreich"); }, color: "var(--c-success)" },
  error: { get label() { return tc("wf", "Fehler"); }, color: "var(--c-danger)" },
  cancelled: { get label() { return t("abgebrochen"); }, color: "var(--c-subtle)" },
};

export const STEP_STATUS: Record<WfStepStatus, { label: string; color: string }> = {
  running: { get label() { return t("läuft"); }, color: "var(--c-primary)" },
  waiting: { get label() { return tc("wf", "wartet"); }, color: "var(--c-warning)" },
  ok: { label: "ok", color: "var(--c-success)" },
  error: { get label() { return tc("wf", "Fehler"); }, color: "var(--c-danger)" },
  skipped: { get label() { return t("übersprungen"); }, color: "var(--c-subtle)" },
  cancelled: { get label() { return t("abgebrochen"); }, color: "var(--c-subtle)" },
};

export const TRIGGER_LABEL: Record<string, string> = {
  get manual() { return t("manuell"); },
  get schedule() { return t("Zeitplan"); },
  get application_created() { return t("neue Bewerbung"); },
  get status_changed() { return t("Statuswechsel"); },
  get job_found() { return t("neue Stelle"); },
  get email_received() { return t("neue E-Mail"); },
  get appointment_created() { return t("neuer Termin"); },
};

/** Bezeichnung eines Auslösers – akzeptiert Lauf-Auslöser („email_received“) und Knotentypen („trigger.email_received“) */
export const triggerLabel = (k: string) => TRIGGER_LABEL[k.replace(/^trigger\./, "")] ?? k;

export const REF_LABEL: Record<Exclude<WfRefType, "">, string> = {
  get application() { return t("Bewerbung"); },
  get job() { return t("Stelle"); },
  get email() { return t("E-Mail"); },
  get appointment() { return t("Termin"); },
};

export const EFFECT_LABEL: Record<string, string> = {
  get task() { return t("Aufgabe"); },
  get appointment() { return t("Termin"); },
  get email_draft() { return t("E-Mail-Entwurf"); },
  get document() { return t("Dokument"); },
  get application() { return t("Bewerbung"); },
};

/** Bezeichnung eines Ausgangs (Zweig) am Knoten bzw. an der Verbindung */
export function branchLabel(b: string | null | undefined): string {
  switch (b ?? "") {
    case "true":
      return t("ja");
    case "false":
      return t("nein");
    case "approved":
      return t("freigegeben");
    case "rejected":
      return t("abgelehnt");
    default:
      return b ?? "";
  }
}

export function fmtDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return "–";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const s = ms / 1000;
  if (s < 60) {
    const v = s.toFixed(s < 10 ? 1 : 0);
    return `${getLang() === "de" ? v.replace(".", ",") : v} s`;
  }
  const m = Math.floor(s / 60);
  return `${m} min ${Math.round(s - m * 60)} s`;
}

/** Laufzeit zwischen zwei ISO-Zeitpunkten (oder bis jetzt) */
export function runtimeMs(start: string | null, end: string | null, now = Date.now()): number | null {
  if (!start) return null;
  const a = Date.parse(start);
  const b = end ? Date.parse(end) : now;
  return Number.isFinite(a) && Number.isFinite(b) ? Math.max(0, b - a) : null;
}

/** Neue, eindeutige Knotenkennung (Format wie in Rust geprüft: [A-Za-z0-9_-], max. 40 Zeichen) */
export function newNodeId(typeKey: string, existing: Iterable<string>): string {
  const taken = new Set(existing);
  const base = (typeKey.split(".").pop() ?? "n").replace(/[^A-Za-z0-9_-]/g, "").slice(0, 30) || "n";
  if (!taken.has(base)) return base;
  for (let i = 2; ; i++) {
    const id = `${base}_${i}`;
    if (!taken.has(id)) return id;
  }
}

/** Vorgabewerte eines Knotentyps (sichtbar im Formular; leere Vorgaben entfallen) */
export function defaultConfig(nt: WfNodeType): Record<string, string> {
  const c: Record<string, string> = {};
  for (const f of nt.fields) if (f.default !== "") c[f.key] = f.default;
  return c;
}

/** Würde die Verbindung source→target einen Kreis bilden? (gerichteter Pfad target ⇝ source) */
export function createsCycle(edges: { source: string; target: string }[], source: string, target: string): boolean {
  if (source === target) return true;
  const out = new Map<string, string[]>();
  for (const e of edges) out.set(e.source, [...(out.get(e.source) ?? []), e.target]);
  const seen = new Set<string>();
  const stack = [target];
  while (stack.length) {
    const n = stack.pop()!;
    if (n === source) return true;
    if (seen.has(n)) continue;
    seen.add(n);
    stack.push(...(out.get(n) ?? []));
  }
  return false;
}

/**
 * Sofortprüfung einer neuen Verbindung im Editor. Gibt einen Grund zurück, wenn sie unzulässig ist
 * (dieselben Regeln wie in Rust: kein Eingang am Auslöser, keine Doppelungen, keine Kreise).
 */
export function connectionProblem(
  graph: WfGraph,
  types: Map<string, WfNodeType>,
  c: { source: string; target: string; branch: string },
): string | null {
  const src = graph.nodes.find((n) => n.id === c.source);
  const dst = graph.nodes.find((n) => n.id === c.target);
  if (!src || !dst) return t("Knoten nicht gefunden");
  if (c.source === c.target) return t("Ein Knoten kann nicht mit sich selbst verbunden werden");
  if (types.get(dst.type)?.category === "trigger") return t("Der Auslöser hat keinen Eingang");
  const outs = types.get(src.type)?.outputs ?? [""];
  if (!outs.includes(c.branch)) return t("Unbekannter Ausgang");
  if (graph.edges.some((e) => e.source === c.source && e.target === c.target && (e.branch ?? "") === c.branch)) return t("Verbindung besteht bereits");
  if (createsCycle(graph.edges, c.source, c.target)) return t("Kreise sind nicht erlaubt (Schutz vor Endlosschleifen)");
  return null;
}

/** Position für einen neu hinzugefügten Knoten: unter dem untersten vorhandenen Knoten */
export function nextPosition(nodes: Pick<WfNode, "x" | "y">[]): { x: number; y: number } {
  if (!nodes.length) return { x: 0, y: 0 };
  const maxY = Math.max(...nodes.map((n) => n.y ?? 0));
  const xs = nodes.filter((n) => (n.y ?? 0) === maxY).map((n) => n.x ?? 0);
  return { x: Math.min(...xs), y: maxY + 130 };
}

/** Editor-Knoten/-Verbindungen (React Flow) → gespeicherter Graph */
export function toGraph(
  nodes: { id: string; position: { x: number; y: number }; data: { node: WfNode } }[],
  edges: { source: string; target: string; sourceHandle?: string | null }[],
): WfGraph {
  return {
    nodes: nodes.map((n) => {
      const { config, label, continue_on_error } = n.data.node;
      const out: WfNode = { id: n.id, type: n.data.node.type, x: Math.round(n.position.x), y: Math.round(n.position.y) };
      if (label?.trim()) out.label = label.trim();
      if (config && Object.keys(config).length) out.config = config;
      if (continue_on_error) out.continue_on_error = true;
      return out;
    }),
    edges: edges.map((e) => (e.sourceHandle ? { source: e.source, target: e.target, branch: e.sourceHandle } : { source: e.source, target: e.target })),
  };
}

/** Kennung einer Verbindung im Editor */
export const edgeId = (e: { source: string; target: string; branch?: string | null }) => `${e.source}->${e.target}:${e.branch ?? ""}`;

/** Ist ein Knotentyp noch nicht ausführbar (geplante Phase)? */
export const isPlanned = (nt: WfNodeType | undefined) => nt?.phase != null;
