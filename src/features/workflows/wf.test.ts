import { describe, expect, it } from "vitest";
import type { WfNodeType } from "@/lib/types";
import { branchLabel, triggerLabel, connectionProblem, createsCycle, defaultConfig, fmtDuration, newNodeId, nextPosition, runtimeMs, toGraph } from "./wf";

const t = (key: string, category: WfNodeType["category"], outputs = [""], fields: WfNodeType["fields"] = []): WfNodeType => ({
  key, category, name: key, description: "", phase: null, fields, outputs, needs: "", uses_ai: false,
});
const types = new Map([
  ["trigger.manual", t("trigger.manual", "trigger")],
  ["condition.compare", t("condition.compare", "condition", ["true", "false"])],
  ["action.create_task", t("action.create_task", "action")],
]);
const graph = {
  nodes: [
    { id: "t", type: "trigger.manual" },
    { id: "c", type: "condition.compare" },
    { id: "a", type: "action.create_task" },
    { id: "b", type: "action.create_task" },
  ],
  edges: [{ source: "t", target: "c" }, { source: "c", target: "a", branch: "true" }],
};

describe("Workflow-Editor-Hilfen", () => {
  it("erkennt Kreise vor dem Speichern", () => {
    expect(createsCycle(graph.edges, "a", "t")).toBe(true);
    expect(createsCycle(graph.edges, "a", "b")).toBe(false);
    expect(createsCycle([], "x", "x")).toBe(true);
  });

  it("prüft Verbindungen wie das Backend", () => {
    expect(connectionProblem(graph, types, { source: "a", target: "t", branch: "" })).toMatch(/Auslöser/);
    expect(connectionProblem(graph, types, { source: "a", target: "c", branch: "" })).toMatch(/Kreise/);
    expect(connectionProblem(graph, types, { source: "c", target: "a", branch: "true" })).toMatch(/besteht/);
    expect(connectionProblem(graph, types, { source: "c", target: "b", branch: "vielleicht" })).toMatch(/Ausgang/);
    expect(connectionProblem(graph, types, { source: "c", target: "b", branch: "false" })).toBeNull();
    expect(connectionProblem(graph, types, { source: "b", target: "b", branch: "" })).toMatch(/selbst/);
  });

  it("vergibt eindeutige, gültige Kennungen", () => {
    expect(newNodeId("action.create_task", ["t"])).toBe("create_task");
    expect(newNodeId("action.create_task", ["create_task", "create_task_2"])).toBe("create_task_3");
    expect(newNodeId("x.ä-ö", [])).toBe("-");
  });

  it("übernimmt nur nicht-leere Vorgabewerte", () => {
    const f = (key: string, def: string) => ({ key, label: key, kind: "text" as const, options: [], required: false, default: def, help: "", min: null, max: null });
    expect(defaultConfig(t("x", "action", [""], [f("a", "1"), f("b", "")]))).toEqual({ a: "1" });
  });

  it("wandelt Editorzustand in den gespeicherten Graphen", () => {
    const g = toGraph(
      [
        { id: "t", position: { x: 10.4, y: 0 }, data: { node: { id: "t", type: "trigger.manual", label: "  " } } },
        { id: "c", position: { x: 0, y: 120.6 }, data: { node: { id: "c", type: "condition.compare", config: { field: "score" }, continue_on_error: true } } },
      ],
      [{ source: "t", target: "c", sourceHandle: null }, { source: "c", target: "a", sourceHandle: "true" }],
    );
    expect(g.nodes).toEqual([
      { id: "t", type: "trigger.manual", x: 10, y: 0 },
      { id: "c", type: "condition.compare", x: 0, y: 121, config: { field: "score" }, continue_on_error: true },
    ]);
    expect(g.edges).toEqual([{ source: "t", target: "c" }, { source: "c", target: "a", branch: "true" }]);
  });

  it("formatiert Zweige, Dauer und Position", () => {
    expect([triggerLabel("trigger.email_received"), triggerLabel("schedule"), triggerLabel("x")]).toEqual(["neue E-Mail", "Zeitplan", "x"]);
    expect([branchLabel("true"), branchLabel("rejected"), branchLabel("")]).toEqual(["ja", "abgelehnt", ""]);
    expect([fmtDuration(450), fmtDuration(2500), fmtDuration(125000), fmtDuration(null)]).toEqual(["450 ms", "2,5 s", "2 min 5 s", "–"]);
    expect(runtimeMs("2026-01-01T10:00:00Z", "2026-01-01T10:00:03Z")).toBe(3000);
    expect(runtimeMs(null, null)).toBeNull();
    expect(nextPosition([{ x: 0, y: 0 }, { x: 200, y: 130 }, { x: -50, y: 130 }])).toEqual({ x: -50, y: 260 });
  });
});
