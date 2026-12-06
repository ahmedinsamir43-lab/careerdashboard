//! Workflow-Graph (JSON) und Validierung: genau ein Auslöser, bekannte Knotentypen, gültige
//! Einstellungen, Verbindungen nur über vorhandene Ausgänge, keine Zyklen (Schutz vor Endlosschleifen),
//! alle Knoten vom Auslöser erreichbar. Ungültige Graphen werden nicht gespeichert.

use super::catalog::{self, NodeType};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_NODES: usize = 40;
pub const MAX_EDGES: usize = 100;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct GNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub config: Map<String, Value>,
    /// Fehler dieses Knotens beenden den Lauf nicht (Folgeknoten laufen weiter)
    #[serde(default)]
    pub continue_on_error: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct GEdge {
    pub source: String,
    pub target: String,
    /// Zweig des Quellknotens ("" = Standard, "true"/"false", "approved"/"rejected")
    #[serde(default)]
    pub branch: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Graph {
    #[serde(default)]
    pub nodes: Vec<GNode>,
    #[serde(default)]
    pub edges: Vec<GEdge>,
}

#[derive(Debug, Default, Serialize)]
pub struct Checked {
    /// Ausführungsreihenfolge (topologisch, bei Gleichstand von oben nach unten / links nach rechts)
    pub order: Vec<usize>,
    pub trigger: usize,
    pub warnings: Vec<String>,
}

impl Graph {
    pub fn node(&self, id: &str) -> Option<&GNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn incoming<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a GEdge> + 'a {
        self.edges.iter().filter(move |e| e.target == id)
    }
}

fn name_of(n: &GNode, t: Option<&NodeType>) -> String {
    if !n.label.trim().is_empty() {
        format!("„{}“", n.label.trim())
    } else {
        format!("„{}“ ({})", t.map(|t| t.name).unwrap_or(&n.kind), n.id)
    }
}

fn check_config(n: &GNode, t: &NodeType, errors: &mut Vec<String>) {
    let who = name_of(n, Some(t));
    for k in n.config.keys() {
        if !t.fields.iter().any(|f| f.key == k) {
            errors.push(format!("{who}: unbekannte Einstellung „{k}“"));
        }
    }
    for f in t.fields {
        let v = n.config.get(f.key);
        let s = match v {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(x)) => x.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(_) => {
                errors.push(format!("{who}: „{}“ hat ein ungültiges Format", f.label));
                continue;
            }
        };
        if s.is_empty() {
            // Fehlender Schlüssel ⇒ Vorgabewert (siehe `cfg`); nur ein leerer Pflichtwert ohne Vorgabe ist ein Fehler
            if f.required && (v.is_some() || f.default.is_empty()) {
                errors.push(format!("{who}: „{}“ fehlt", f.label));
            }
            continue;
        }
        match f.kind {
            "number" => match s.parse::<f64>() {
                Ok(x) if x.is_finite() && f.min.map_or(true, |m| x >= m) && f.max.map_or(true, |m| x <= m) => {}
                _ => errors.push(format!("{who}: „{}“ muss eine Zahl{} sein", f.label, match (f.min, f.max) {
                    (Some(a), Some(b)) => format!(" zwischen {a} und {b}"),
                    _ => String::new(),
                })),
            },
            "select" => {
                if !f.options.iter().any(|o| o.0 == s) {
                    errors.push(format!("{who}: „{}“ hat einen ungültigen Wert", f.label));
                }
            }
            "multiselect" => {
                for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    if !f.options.iter().any(|o| o.0 == part) {
                        errors.push(format!("{who}: „{}“ enthält einen ungültigen Wert ({part})", f.label));
                    }
                }
            }
            "time" => {
                if chrono::NaiveTime::parse_from_str(&s, "%H:%M").is_err() {
                    errors.push(format!("{who}: „{}“ muss eine Uhrzeit (HH:MM) sein", f.label));
                }
            }
            "textarea" => {
                if s.chars().count() > 2000 {
                    errors.push(format!("{who}: „{}“ ist zu lang (max. 2000 Zeichen)", f.label));
                }
            }
            _ => {
                if s.chars().count() > 300 || s.contains(['\r', '\n']) {
                    errors.push(format!("{who}: „{}“ ist zu lang oder enthält Zeilenumbrüche", f.label));
                }
            }
        }
    }
}

/// Prüft den Graphen. Fehler verhindern Speichern und Ausführen; Warnungen nicht.
pub fn validate(g: &Graph) -> Result<Checked, Vec<String>> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if g.nodes.is_empty() {
        return Err(vec!["Der Workflow ist leer – mindestens ein Auslöser ist nötig.".into()]);
    }
    if g.nodes.len() > MAX_NODES {
        errors.push(format!("Zu viele Knoten (max. {MAX_NODES})"));
    }
    if g.edges.len() > MAX_EDGES {
        errors.push(format!("Zu viele Verbindungen (max. {MAX_EDGES})"));
    }
    let mut ids = HashSet::new();
    for n in &g.nodes {
        if n.id.is_empty() || n.id.len() > 40 || !n.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            errors.push(format!("Ungültige Knoten-ID „{}“", n.id.chars().take(40).collect::<String>()));
        }
        if !ids.insert(n.id.as_str()) {
            errors.push(format!("Knoten-ID „{}“ ist doppelt", n.id));
        }
        if n.label.chars().count() > 80 {
            errors.push(format!("Bezeichnung von „{}“ ist zu lang (max. 80 Zeichen)", n.id));
        }
        match catalog::node(&n.kind) {
            None => errors.push(format!("Unbekannter Knotentyp „{}“", n.kind)),
            Some(t) => {
                check_config(n, t, &mut errors);
                if let Some(p) = t.phase {
                    warnings.push(format!("{} ist für Phase {p} geplant und wird im Lauf übersprungen.", name_of(n, Some(t))));
                }
            }
        }
    }
    let triggers: Vec<usize> = g.nodes.iter().enumerate().filter(|(_, n)| catalog::node(&n.kind).is_some_and(|t| t.category == "trigger")).map(|(i, _)| i).collect();
    match triggers.len() {
        0 => errors.push("Es fehlt ein Auslöser (Trigger).".into()),
        1 => {}
        _ => errors.push("Nur ein Auslöser je Workflow erlaubt.".into()),
    }
    let mut seen = HashSet::new();
    for e in &g.edges {
        let (Some(s), Some(t)) = (g.node(&e.source), g.node(&e.target)) else {
            errors.push(format!("Verbindung {} → {} verweist auf einen fehlenden Knoten", e.source, e.target));
            continue;
        };
        if e.source == e.target {
            errors.push(format!("{} ist mit sich selbst verbunden", name_of(s, catalog::node(&s.kind))));
        }
        if let Some(st) = catalog::node(&s.kind) {
            if !st.outputs.contains(&e.branch.as_str()) {
                errors.push(format!("{} hat keinen Ausgang „{}“", name_of(s, Some(st)), e.branch));
            }
        }
        if catalog::node(&t.kind).is_some_and(|t| t.category == "trigger") {
            errors.push("Ein Auslöser kann keine eingehende Verbindung haben.".into());
        }
        if !seen.insert((e.source.as_str(), e.target.as_str(), e.branch.as_str())) {
            errors.push(format!("Verbindung {} → {} ist doppelt", e.source, e.target));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // Topologische Sortierung (Kahn); Rest ⇒ Zyklus
    let idx: HashMap<&str, usize> = g.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut indeg = vec![0usize; g.nodes.len()];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    for e in &g.edges {
        let (s, t) = (idx[e.source.as_str()], idx[e.target.as_str()]);
        if !succ[s].contains(&t) {
            succ[s].push(t);
            indeg[t] += 1;
        }
    }
    let pos = |i: usize| (g.nodes[i].y, g.nodes[i].x);
    let mut ready: Vec<usize> = (0..g.nodes.len()).filter(|&i| indeg[i] == 0).collect();
    let mut order = Vec::with_capacity(g.nodes.len());
    while !ready.is_empty() {
        ready.sort_by(|a, b| pos(*b).partial_cmp(&pos(*a)).unwrap_or(std::cmp::Ordering::Equal));
        let i = ready.pop().unwrap_or_default();
        order.push(i);
        for &t in &succ[i] {
            indeg[t] -= 1;
            if indeg[t] == 0 {
                ready.push(t);
            }
        }
    }
    if order.len() != g.nodes.len() {
        return Err(vec!["Der Workflow enthält einen Kreis (Schleife). Schleifen sind zum Schutz vor Endlosläufen nicht erlaubt.".into()]);
    }
    // Erreichbarkeit vom Auslöser
    let trigger = triggers[0];
    let mut reach = vec![false; g.nodes.len()];
    let mut q = VecDeque::from([trigger]);
    reach[trigger] = true;
    while let Some(i) = q.pop_front() {
        for &t in &succ[i] {
            if !reach[t] {
                reach[t] = true;
                q.push_back(t);
            }
        }
    }
    let unreachable: Vec<String> = (0..g.nodes.len()).filter(|&i| !reach[i]).map(|i| name_of(&g.nodes[i], catalog::node(&g.nodes[i].kind))).collect();
    if !unreachable.is_empty() {
        return Err(vec![format!("Nicht mit dem Auslöser verbunden: {}", unreachable.join(", "))]);
    }
    for n in &g.nodes {
        if let Some(t) = catalog::node(&n.kind) {
            for b in t.outputs.iter().filter(|b| !b.is_empty()) {
                if !g.edges.iter().any(|e| e.source == n.id && e.branch == *b) && t.category == "condition" && *b == "true" {
                    warnings.push(format!("{}: Zweig „ja“ ist nicht verbunden.", name_of(n, Some(t))));
                }
            }
        }
    }
    Ok(Checked { order, trigger, warnings })
}

pub fn parse(s: &str) -> Result<Graph, String> {
    serde_json::from_str(s).map_err(|e| format!("Ungültiges Workflow-Format: {e}"))
}

/// Einstellung als Text (Zahlen/Bool werden umgewandelt)
pub fn cfg(n: &GNode, key: &str) -> String {
    let def = catalog::node(&n.kind).and_then(|t| t.fields.iter().find(|f| f.key == key)).map(|f| f.default).unwrap_or("");
    match n.config.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        Some(Value::Number(x)) => x.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => def.to_string(),
    }
}

pub fn cfg_num(n: &GNode, key: &str) -> f64 {
    cfg(n, key).parse().unwrap_or(0.0)
}

pub fn cfg_list(n: &GNode, key: &str) -> Vec<String> {
    cfg(n, key).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn g(v: Value) -> Graph {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn valid_graph_and_order() {
        let gr = g(json!({"nodes": [
            {"id": "t", "type": "trigger.application_created", "y": 0},
            {"id": "m", "type": "action.match_rules", "y": 100},
            {"id": "c", "type": "condition.compare", "y": 200, "config": {"field": "score", "op": ">=", "value": "60"}},
            {"id": "a", "type": "action.create_task", "y": 300, "x": 0},
            {"id": "b", "type": "action.set_status", "y": 300, "x": 200, "config": {"status": "withdrawn"}},
        ], "edges": [
            {"source": "t", "target": "m"}, {"source": "m", "target": "c"},
            {"source": "c", "target": "a", "branch": "true"}, {"source": "c", "target": "b", "branch": "false"},
        ]}));
        let c = validate(&gr).unwrap();
        let ids: Vec<&str> = c.order.iter().map(|&i| gr.nodes[i].id.as_str()).collect();
        assert_eq!(ids, ["t", "m", "c", "a", "b"]);
    }

    #[test]
    fn rejects_bad_graphs() {
        let err = |v: Value| validate(&g(v)).unwrap_err().join(" | ");
        assert!(err(json!({"nodes": []})).contains("leer"));
        assert!(err(json!({"nodes": [{"id": "a", "type": "action.report"}]})).contains("Auslöser"));
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "u", "type": "trigger.schedule"}]})).contains("Nur ein Auslöser"));
        // Zyklus
        let cyc = err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "action.report"}, {"id": "b", "type": "action.report"}],
            "edges": [{"source": "t", "target": "a"}, {"source": "a", "target": "b"}, {"source": "b", "target": "a"}]}));
        assert!(cyc.contains("Kreis"), "{cyc}");
        // nicht verbunden
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "action.report"}]})).contains("Nicht mit dem Auslöser"));
        // falscher Zweig, unbekannter Typ, ungültige Einstellung
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "action.report"}], "edges": [{"source": "t", "target": "a", "branch": "true"}]})).contains("keinen Ausgang"));
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "shell.exec"}], "edges": [{"source": "t", "target": "a"}]})).contains("Unbekannter Knotentyp"));
        let bad = err(json!({"nodes": [{"id": "t", "type": "trigger.schedule", "config": {"time": "25:99", "days": "sometimes", "evil": 1}}]}));
        assert!(bad.contains("Uhrzeit") && bad.contains("ungültigen Wert") && bad.contains("unbekannte Einstellung"), "{bad}");
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.job_found", "config": {"min_score": 150}}]})).contains("zwischen 0 und 100"));
        assert!(err(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "action.report"}], "edges": [{"source": "a", "target": "t"}, {"source": "t", "target": "a"}]})).contains("eingehende"));
    }

    #[test]
    fn all_node_types_are_executable() {
        // Seit Phase 7 ist kein Knotentyp mehr gesperrt; der Mechanismus für geplante Knoten bleibt erhalten.
        assert!(crate::workflow::catalog::NODES.iter().all(|t| t.phase.is_none()));
        let c = validate(&g(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "r", "type": "agent.cover_letter"}], "edges": [{"source": "t", "target": "r"}]}))).unwrap();
        assert!(c.warnings.iter().all(|w| !w.contains("Phase")));
    }
    #[test]
    fn defaults_fill_missing_but_not_explicit_empty() {
        let mk = |cfg: Value| g(json!({"nodes": [
            {"id": "t", "type": "trigger.manual"}, {"id": "k", "type": "action.create_task", "config": cfg}
        ], "edges": [{"source": "t", "target": "k"}]}));
        assert!(validate(&mk(json!({}))).is_ok());
        let e = validate(&mk(json!({"title": "  "}))).unwrap_err();
        assert!(e[0].contains("Titel") && e[0].contains("fehlt"), "{e:?}");
        assert_eq!(cfg(&mk(json!({})).nodes[1], "priority"), "2");
    }

}
