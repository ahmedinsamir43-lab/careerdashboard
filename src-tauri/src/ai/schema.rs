//! Schlanke JSON-Schema-Prüfung für KI-Antworten (Teilmenge: type, properties, required,
//! items, enum, minimum/maximum, minLength/maxLength, maxItems). Keine externen Referenzen.

use serde_json::Value;

pub fn validate(v: &Value, schema: &Value) -> Result<(), Vec<String>> {
    let mut errs = Vec::new();
    check(v, schema, "$", &mut errs);
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

fn type_ok(v: &Value, t: &str) -> bool {
    match t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.as_i64().is_some() || v.as_f64().is_some_and(|f| f.fract() == 0.0),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        _ => true,
    }
}

fn check(v: &Value, s: &Value, path: &str, errs: &mut Vec<String>) {
    if errs.len() > 20 {
        return;
    }
    match &s["type"] {
        Value::String(t) if !type_ok(v, t) => {
            errs.push(format!("{path}: erwartet {t}"));
            return;
        }
        Value::Array(ts) if !ts.iter().filter_map(Value::as_str).any(|t| type_ok(v, t)) => {
            errs.push(format!("{path}: unerwarteter Typ"));
            return;
        }
        _ => {}
    }
    if let Some(e) = s["enum"].as_array() {
        if !e.contains(v) {
            errs.push(format!("{path}: Wert nicht erlaubt"));
        }
    }
    if let Some(n) = v.as_f64() {
        if s["minimum"].as_f64().is_some_and(|m| n < m) || s["maximum"].as_f64().is_some_and(|m| n > m) {
            errs.push(format!("{path}: außerhalb des Wertebereichs"));
        }
    }
    if let Some(t) = v.as_str() {
        let len = t.chars().count() as u64;
        if s["minLength"].as_u64().is_some_and(|m| len < m) || s["maxLength"].as_u64().is_some_and(|m| len > m) {
            errs.push(format!("{path}: Länge ungültig"));
        }
    }
    if let Some(o) = v.as_object() {
        for r in s["required"].as_array().map(|a| a.as_slice()).unwrap_or_default() {
            if let Some(k) = r.as_str() {
                if !o.contains_key(k) {
                    errs.push(format!("{path}.{k}: fehlt"));
                }
            }
        }
        if let Some(props) = s["properties"].as_object() {
            for (k, sub) in props {
                if let Some(x) = o.get(k) {
                    check(x, sub, &format!("{path}.{k}"), errs);
                }
            }
        }
    }
    if let Some(a) = v.as_array() {
        if s["maxItems"].as_u64().is_some_and(|m| a.len() as u64 > m) {
            errs.push(format!("{path}: zu viele Einträge"));
        }
        if !s["items"].is_null() {
            for (i, x) in a.iter().enumerate() {
                check(x, &s["items"], &format!("{path}[{i}]"), errs);
            }
        }
    }
}

/// Extrahiert JSON aus einer Modellantwort (auch wenn das Modell Text oder ```json-Blöcke drumherum schreibt).
pub fn extract_json(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str(t) {
        return Some(v);
    }
    let start = t.find(['{', '['])?;
    let end = t.rfind(['}', ']'])?;
    (end > start).then(|| serde_json::from_str(&t[start..=end]).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_subset() {
        let s = json!({"type":"object","required":["a","b"],"properties":{"a":{"type":"string","maxLength":3},"b":{"type":"array","maxItems":2,"items":{"type":"object","required":["s"],"properties":{"s":{"enum":["met","missing"]},"n":{"type":"integer","minimum":0,"maximum":100}}}}}});
        assert!(validate(&json!({"a":"ok","b":[{"s":"met","n":5}]}), &s).is_ok());
        let e = validate(&json!({"a":"lang","b":[{"s":"x","n":101},{"s":"met"},{"s":"met"}]}), &s).unwrap_err();
        assert!(e.iter().any(|x| x.contains("$.a")));
        assert!(e.iter().any(|x| x.contains("zu viele")));
        assert!(e.iter().any(|x| x.contains("nicht erlaubt")));
        assert!(e.iter().any(|x| x.contains("Wertebereich")));
        assert!(validate(&json!({"a":"x"}), &s).unwrap_err()[0].contains("b: fehlt"));
    }

    #[test]
    fn extracts_json() {
        assert_eq!(extract_json("Hier: ```json\n{\"a\":1}\n``` fertig"), Some(json!({"a":1})));
        assert_eq!(extract_json("kein json"), None);
    }
}
