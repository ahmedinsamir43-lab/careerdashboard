-- CAREER OS – KI-Warteschlange und Matching-Berichte (Phase 3)

-- Persistente KI-Warteschlange: ein Worker arbeitet Aufträge sequenziell ab (Priorität 1 = hoch).
CREATE TABLE ai_jobs (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  agent        TEXT NOT NULL,
  status       TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','running','done','error','cancelled')),
  priority     INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  ref_type     TEXT NOT NULL DEFAULT '',       -- z. B. 'application', 'document', 'profile'
  ref_id       INTEGER,
  input        TEXT NOT NULL DEFAULT '{}',     -- JSON
  output       TEXT,                           -- JSON (schema-validiert)
  error        TEXT NOT NULL DEFAULT '',
  cache_key    TEXT NOT NULL DEFAULT '',
  cached       INTEGER NOT NULL DEFAULT 0,     -- Ergebnis aus Cache übernommen
  provider     TEXT NOT NULL DEFAULT '',
  model        TEXT NOT NULL DEFAULT '',
  attempts     INTEGER NOT NULL DEFAULT 0,
  tokens_in    INTEGER,
  tokens_out   INTEGER,
  duration_ms  INTEGER,
  cost_eur     REAL NOT NULL DEFAULT 0,        -- lokal: 0 (gemessen); Cloud-Provider sind deaktiviert
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  started_at   TEXT,
  finished_at  TEXT
);
CREATE INDEX idx_ai_jobs_queue ON ai_jobs (status, priority, id);
CREATE INDEX idx_ai_jobs_cache ON ai_jobs (cache_key);
CREATE INDEX idx_ai_jobs_ref ON ai_jobs (ref_type, ref_id);

-- Matching-Berichte (regelbasiert, optional mit KI-Einschätzung)
CREATE TABLE match_reports (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  subject_type  TEXT NOT NULL CHECK (subject_type IN ('application','job')),
  subject_id    INTEGER NOT NULL,
  rule_score    REAL,
  ai_score      REAL,
  report        TEXT NOT NULL DEFAULT '{}',
  ai_job_id     INTEGER REFERENCES ai_jobs(id) ON DELETE SET NULL,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_match_subject ON match_reports (subject_type, subject_id, id DESC);
