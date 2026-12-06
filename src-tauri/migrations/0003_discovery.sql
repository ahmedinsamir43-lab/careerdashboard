-- CAREER OS – Job Discovery (Source-Adapter, Suchprofile, Feed, Suchmonitor)

-- Quellen und ihr Zustand. Zulässigkeit (policy) wird im Code je Quelle festgelegt und hier nur gespiegelt.
CREATE TABLE job_sources (
  key           TEXT PRIMARY KEY,               -- z. B. 'ba', 'greenhouse', 'rss', 'mail', 'indeed'
  enabled       INTEGER NOT NULL DEFAULT 1,
  config        TEXT NOT NULL DEFAULT '{}',     -- JSON (z. B. RSS-URLs), keine Geheimnisse
  last_status   TEXT NOT NULL DEFAULT 'idle' CHECK (last_status IN ('idle','ok','error','blocked','skipped')),
  last_error    TEXT NOT NULL DEFAULT '',
  last_run_at   TEXT,
  updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE search_profiles (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  name              TEXT NOT NULL,
  titles            TEXT NOT NULL DEFAULT '[]',   -- JSON-Liste (DE + EN)
  keywords          TEXT NOT NULL DEFAULT '',
  regions           TEXT NOT NULL DEFAULT '[]',   -- JSON-Liste von Orten/Regionen
  radius_km         INTEGER NOT NULL DEFAULT 25 CHECK (radius_km BETWEEN 0 AND 500),
  remote            TEXT NOT NULL DEFAULT 'any' CHECK (remote IN ('any','onsite','hybrid','remote')),
  salary_min        INTEGER,
  industries        TEXT NOT NULL DEFAULT '',
  career_level      TEXT NOT NULL DEFAULT '' ,    -- '', 'student', 'entry', 'professional', 'senior', 'lead'
  employment_types  TEXT NOT NULL DEFAULT '[]',   -- JSON: fulltime, parttime, internship, working_student, contract
  exclude_keywords  TEXT NOT NULL DEFAULT '',
  exclude_companies TEXT NOT NULL DEFAULT '',
  sources           TEXT NOT NULL DEFAULT '[]',   -- JSON-Liste von Quellen-Keys
  schedule          TEXT NOT NULL DEFAULT 'manual' CHECK (schedule IN ('manual','daily','weekly')),
  enabled           INTEGER NOT NULL DEFAULT 1,
  last_run_at       TEXT,
  created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Unternehmens-Watchlist; Karriereseite wahlweise über ATS-API (greenhouse/lever/personio/smartrecruiters) oder URL
CREATE TABLE company_watchlist (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  name            TEXT NOT NULL,
  company_id      INTEGER REFERENCES companies(id) ON DELETE SET NULL,
  ats             TEXT NOT NULL DEFAULT 'url' CHECK (ats IN ('url','greenhouse','lever','personio','smartrecruiters')),
  ats_token       TEXT NOT NULL DEFAULT '',   -- Board-/Firmenkennung beim ATS
  careers_url     TEXT NOT NULL DEFAULT '',
  notes           TEXT NOT NULL DEFAULT '',
  enabled         INTEGER NOT NULL DEFAULT 1,
  last_checked_at TEXT,
  last_status     TEXT NOT NULL DEFAULT '',
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE jobs (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  source          TEXT NOT NULL,
  external_id     TEXT NOT NULL,
  url             TEXT NOT NULL DEFAULT '',
  title           TEXT NOT NULL,
  company         TEXT NOT NULL DEFAULT '',
  location        TEXT NOT NULL DEFAULT '',
  remote_type     TEXT NOT NULL DEFAULT '' CHECK (remote_type IN ('','onsite','hybrid','remote')),
  employment_type TEXT NOT NULL DEFAULT '',
  salary_min      REAL,
  salary_max      REAL,
  salary_text     TEXT NOT NULL DEFAULT '',
  published_at    TEXT,
  valid_through   TEXT,
  description     TEXT NOT NULL DEFAULT '',
  tasks           TEXT NOT NULL DEFAULT '',
  requirements    TEXT NOT NULL DEFAULT '',
  completeness    TEXT NOT NULL DEFAULT 'full' CHECK (completeness IN ('full','partial')),
  fingerprint     TEXT NOT NULL,
  duplicate_of    INTEGER REFERENCES jobs(id) ON DELETE SET NULL,
  state           TEXT NOT NULL DEFAULT 'new' CHECK (state IN ('new','seen','favorite','dismissed','applied','expired')),
  score           REAL,
  score_details   TEXT NOT NULL DEFAULT '{}',
  application_id  INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  profile_id      INTEGER REFERENCES search_profiles(id) ON DELETE SET NULL,
  first_seen_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  last_seen_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (source, external_id)
);
CREATE INDEX idx_jobs_fp ON jobs (fingerprint);
CREATE INDEX idx_jobs_feed ON jobs (duplicate_of, state, score DESC);

CREATE TABLE search_runs (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  profile_id   INTEGER REFERENCES search_profiles(id) ON DELETE SET NULL,
  trigger      TEXT NOT NULL DEFAULT 'manual' CHECK (trigger IN ('manual','schedule','import')),
  status       TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running','ok','partial','error','cancelled')),
  found        INTEGER NOT NULL DEFAULT 0,
  new_count    INTEGER NOT NULL DEFAULT 0,
  duplicates   INTEGER NOT NULL DEFAULT 0,
  filtered     INTEGER NOT NULL DEFAULT 0,
  sources      TEXT NOT NULL DEFAULT '[]',   -- JSON: [{source, status, found, new, error, duration_ms}]
  started_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  finished_at  TEXT
);
CREATE INDEX idx_runs_started ON search_runs (started_at DESC);
