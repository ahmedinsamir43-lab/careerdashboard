-- Phase 5: Workflow Center – Workflows (Graph als JSON), persistente Läufe/Schritte, Ereignis-Outbox.

CREATE TABLE workflows (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
  description   TEXT NOT NULL DEFAULT '',
  -- Vordefinierte Vorlagen (W4) tragen einen Schlüssel; Kopien/eigene Workflows nicht
  builtin_key   TEXT UNIQUE,
  enabled       INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
  graph         TEXT NOT NULL DEFAULT '{"nodes":[],"edges":[]}',
  -- Aus dem Graphen abgeleitet (nur gültige Graphen werden gespeichert) – für die Ereigniszuordnung
  trigger_kind  TEXT NOT NULL DEFAULT 'manual',
  last_run_at   TEXT,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE workflow_runs (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  workflow_id   INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
  status        TEXT NOT NULL DEFAULT 'queued'
                CHECK (status IN ('queued','running','waiting','ok','error','cancelled')),
  trigger       TEXT NOT NULL,
  -- Auslösendes Objekt (Bewerbung, Stelle, E-Mail, Termin) und Ereignisdaten
  ref_type      TEXT NOT NULL DEFAULT '' CHECK (ref_type IN ('','application','job','email','appointment')),
  ref_id        INTEGER,
  payload       TEXT NOT NULL DEFAULT '{}',
  -- Schutz vor Doppelstarts: dasselbe Ereignis startet einen Workflow höchstens einmal
  dedup_key     TEXT,
  -- Kaskadentiefe (Lauf → Aktion → Ereignis → Lauf …) gegen Endlosschleifen
  depth         INTEGER NOT NULL DEFAULT 0 CHECK (depth BETWEEN 0 AND 10),
  graph         TEXT NOT NULL,          -- Momentaufnahme des Graphen beim Start
  current_node  TEXT NOT NULL DEFAULT '',
  error         TEXT NOT NULL DEFAULT '',
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  started_at    TEXT,
  finished_at   TEXT,
  UNIQUE (workflow_id, dedup_key)
);
CREATE INDEX idx_workflow_runs_status ON workflow_runs (status);
CREATE INDEX idx_workflow_runs_wf ON workflow_runs (workflow_id, id);

CREATE TABLE workflow_steps (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id        INTEGER NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
  node_id       TEXT NOT NULL,
  node_type     TEXT NOT NULL,
  status        TEXT NOT NULL DEFAULT 'running'
                CHECK (status IN ('running','waiting','ok','error','skipped','cancelled')),
  output        TEXT NOT NULL DEFAULT '{}',
  message       TEXT NOT NULL DEFAULT '',
  ai_job_id     INTEGER REFERENCES ai_jobs(id) ON DELETE SET NULL,
  attempts      INTEGER NOT NULL DEFAULT 1,
  started_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  finished_at   TEXT,
  -- Jeder Knoten wird je Lauf höchstens einmal ausgeführt (keine doppelten Aktionen bei Wiederaufnahme)
  UNIQUE (run_id, node_id)
);

-- Was ein Lauf angelegt hat (Aufgabe, Termin, Entwurf, Dokument): Nachvollziehbarkeit und Schutz vor
-- doppelten Aktionen bei Wiederaufnahme (Anlage und Eintrag in derselben Transaktion).
CREATE TABLE workflow_effects (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id        INTEGER NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
  node_id       TEXT NOT NULL,
  entity        TEXT NOT NULL CHECK (entity IN ('task','appointment','email_draft','document','application')),
  entity_id     INTEGER NOT NULL,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (run_id, node_id, entity)
);

-- Ereignis-Outbox: per Trigger in derselben Transaktion wie die Änderung geschrieben, unabhängig davon,
-- welcher Codepfad die Änderung auslöst. Die Workflow-Engine ordnet Ereignisse den Workflows zu.
CREATE TABLE workflow_events (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  kind          TEXT NOT NULL CHECK (kind IN ('application_created','status_changed','job_found','email_received','appointment_created')),
  ref_id        INTEGER NOT NULL,
  payload       TEXT NOT NULL DEFAULT '{}',
  -- Von einem Workflow-Lauf verursacht (für Kaskadentiefe und Selbstauslösung)
  origin_run    INTEGER,
  processed     INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_workflow_events_open ON workflow_events (processed, id);

CREATE TRIGGER wf_ev_application AFTER INSERT ON applications BEGIN
  INSERT INTO workflow_events (kind, ref_id, payload) VALUES ('application_created', NEW.id, json_object('status', NEW.status));
END;
CREATE TRIGGER wf_ev_status AFTER INSERT ON application_status_history WHEN NEW.from_status IS NOT NULL BEGIN
  INSERT INTO workflow_events (kind, ref_id, payload)
  VALUES ('status_changed', NEW.application_id, json_object('from', NEW.from_status, 'to', NEW.to_status, 'source', NEW.source));
END;
CREATE TRIGGER wf_ev_job AFTER INSERT ON jobs WHEN NEW.duplicate_of IS NULL BEGIN
  INSERT INTO workflow_events (kind, ref_id, payload) VALUES ('job_found', NEW.id, json_object('source', NEW.source));
END;
CREATE TRIGGER wf_ev_email AFTER INSERT ON emails BEGIN
  INSERT INTO workflow_events (kind, ref_id, payload) VALUES ('email_received', NEW.id, json_object('category', NEW.category, 'source', NEW.source));
END;
-- Fremdtermine aus dem Google-Abgleich lösen nichts aus (nur eigene/lokale Termine)
CREATE TRIGGER wf_ev_appointment AFTER INSERT ON appointments WHEN NEW.source <> 'google' BEGIN
  INSERT INTO workflow_events (kind, ref_id, payload) VALUES ('appointment_created', NEW.id, json_object('kind', NEW.kind, 'source', NEW.source));
END;
