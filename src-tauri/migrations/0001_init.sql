-- CAREER OS – Initialschema (Phase 1)
-- Zeitstempel: ISO-8601 UTC als TEXT. Datumsangaben ohne Uhrzeit: YYYY-MM-DD.

CREATE TABLE settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,            -- JSON
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Master-Profil (genau eine Zeile)
CREATE TABLE profile (
  id               INTEGER PRIMARY KEY CHECK (id = 1),
  first_name       TEXT NOT NULL DEFAULT '',
  last_name        TEXT NOT NULL DEFAULT '',
  headline         TEXT NOT NULL DEFAULT '',
  email            TEXT NOT NULL DEFAULT '',
  phone            TEXT NOT NULL DEFAULT '',
  street           TEXT NOT NULL DEFAULT '',
  postal_code      TEXT NOT NULL DEFAULT '',
  city             TEXT NOT NULL DEFAULT '',
  country          TEXT NOT NULL DEFAULT '',
  birth_date       TEXT,
  website          TEXT NOT NULL DEFAULT '',
  linkedin         TEXT NOT NULL DEFAULT '',
  github           TEXT NOT NULL DEFAULT '',
  summary          TEXT NOT NULL DEFAULT '',
  career_goals     TEXT NOT NULL DEFAULT '',
  interests        TEXT NOT NULL DEFAULT '',
  salary_min       INTEGER,
  salary_max       INTEGER,
  salary_currency  TEXT NOT NULL DEFAULT 'EUR',
  preferred_regions TEXT NOT NULL DEFAULT '',
  remote_preference TEXT NOT NULL DEFAULT 'any' CHECK (remote_preference IN ('any','onsite','hybrid','remote')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT INTO profile (id) VALUES (1);

CREATE TABLE profile_education (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  institution  TEXT NOT NULL,
  degree       TEXT NOT NULL DEFAULT '',
  field        TEXT NOT NULL DEFAULT '',
  location     TEXT NOT NULL DEFAULT '',
  start_date   TEXT,
  end_date     TEXT,
  current      INTEGER NOT NULL DEFAULT 0,
  grade        TEXT NOT NULL DEFAULT '',
  description  TEXT NOT NULL DEFAULT '',
  sort_order   INTEGER NOT NULL DEFAULT 0,
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Berufserfahrung inkl. Experience-Library-Feldern
CREATE TABLE profile_experience (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  company          TEXT NOT NULL,
  title            TEXT NOT NULL,
  location         TEXT NOT NULL DEFAULT '',
  employment_type  TEXT NOT NULL DEFAULT '',
  start_date       TEXT,
  end_date         TEXT,
  current          INTEGER NOT NULL DEFAULT 0,
  description      TEXT NOT NULL DEFAULT '',
  problem          TEXT NOT NULL DEFAULT '',
  task             TEXT NOT NULL DEFAULT '',
  approach         TEXT NOT NULL DEFAULT '',
  methods          TEXT NOT NULL DEFAULT '',
  technologies     TEXT NOT NULL DEFAULT '',
  result           TEXT NOT NULL DEFAULT '',
  impact           TEXT NOT NULL DEFAULT '',
  sort_order       INTEGER NOT NULL DEFAULT 0,
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE profile_projects (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  name          TEXT NOT NULL,
  role          TEXT NOT NULL DEFAULT '',
  context       TEXT NOT NULL DEFAULT '',
  start_date    TEXT,
  end_date      TEXT,
  problem       TEXT NOT NULL DEFAULT '',
  approach      TEXT NOT NULL DEFAULT '',
  methods       TEXT NOT NULL DEFAULT '',
  technologies  TEXT NOT NULL DEFAULT '',
  result        TEXT NOT NULL DEFAULT '',
  impact        TEXT NOT NULL DEFAULT '',
  url           TEXT NOT NULL DEFAULT '',
  sort_order    INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE profile_certificates (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  name        TEXT NOT NULL,
  issuer      TEXT NOT NULL DEFAULT '',
  issued_on   TEXT,
  expires_on  TEXT,
  url         TEXT NOT NULL DEFAULT '',
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE profile_skills (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  name        TEXT NOT NULL,
  category    TEXT NOT NULL DEFAULT 'domain'
              CHECK (category IN ('domain','technical','soft','method','other')),
  level       INTEGER NOT NULL DEFAULT 3 CHECK (level BETWEEN 1 AND 5),
  years       REAL,
  keywords    TEXT NOT NULL DEFAULT '',   -- Synonyme, kommagetrennt (für regelbasiertes Matching)
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE UNIQUE INDEX idx_profile_skills_name ON profile_skills (lower(name));

CREATE TABLE profile_languages (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  language    TEXT NOT NULL,
  level       TEXT NOT NULL DEFAULT 'B2'
              CHECK (level IN ('A1','A2','B1','B2','C1','C2','native')),
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Unternehmen
CREATE TABLE companies (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  name         TEXT NOT NULL,
  website      TEXT NOT NULL DEFAULT '',
  industry     TEXT NOT NULL DEFAULT '',
  size         TEXT NOT NULL DEFAULT '',
  location     TEXT NOT NULL DEFAULT '',
  description  TEXT NOT NULL DEFAULT '',
  notes        TEXT NOT NULL DEFAULT '',
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE UNIQUE INDEX idx_companies_name ON companies (lower(name));

-- Bewerbungen
CREATE TABLE applications (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  company_id       INTEGER NOT NULL REFERENCES companies(id) ON DELETE RESTRICT,
  position         TEXT NOT NULL,
  location         TEXT NOT NULL DEFAULT '',
  remote_type      TEXT NOT NULL DEFAULT 'onsite' CHECK (remote_type IN ('onsite','hybrid','remote')),
  employment_type  TEXT NOT NULL DEFAULT '',
  career_level     TEXT NOT NULL DEFAULT '',
  source           TEXT NOT NULL DEFAULT '',
  job_url          TEXT NOT NULL DEFAULT '',
  job_description  TEXT NOT NULL DEFAULT '',
  salary_min       INTEGER,
  salary_max       INTEGER,
  salary_currency  TEXT NOT NULL DEFAULT 'EUR',
  status           TEXT NOT NULL DEFAULT 'draft' CHECK (status IN
                   ('draft','applied','screening','interview','second_interview','offer','accepted','rejected','withdrawn')),
  sort_order       REAL NOT NULL DEFAULT 0,
  priority         INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  match_score      REAL CHECK (match_score IS NULL OR (match_score >= 0 AND match_score <= 100)),
  applied_on       TEXT,
  deadline         TEXT,
  contact_name     TEXT NOT NULL DEFAULT '',
  contact_email    TEXT NOT NULL DEFAULT '',
  contact_phone    TEXT NOT NULL DEFAULT '',
  notes            TEXT NOT NULL DEFAULT '',
  archived         INTEGER NOT NULL DEFAULT 0,
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_applications_status ON applications (archived, status, sort_order);
CREATE INDEX idx_applications_company ON applications (company_id);

CREATE TABLE application_status_history (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id  INTEGER NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
  from_status     TEXT,
  to_status       TEXT NOT NULL,
  changed_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  source          TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual','rule','workflow','import')),
  note            TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_status_history_app ON application_status_history (application_id, changed_at);

CREATE TABLE application_notes (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id  INTEGER NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
  body            TEXT NOT NULL,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_notes_app ON application_notes (application_id);

-- Aufgaben (optional einer Bewerbung zugeordnet)
CREATE TABLE tasks (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id  INTEGER REFERENCES applications(id) ON DELETE CASCADE,
  title           TEXT NOT NULL,
  description     TEXT NOT NULL DEFAULT '',
  due_on          TEXT,
  priority        INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  done            INTEGER NOT NULL DEFAULT 0,
  done_at         TEXT,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_tasks_open ON tasks (done, due_on);
CREATE INDEX idx_tasks_app ON tasks (application_id);

-- Termine (lokaler Kalender; Google-Sync folgt in Phase 4)
CREATE TABLE appointments (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id  INTEGER REFERENCES applications(id) ON DELETE CASCADE,
  title           TEXT NOT NULL,
  kind            TEXT NOT NULL DEFAULT 'interview'
                  CHECK (kind IN ('interview','deadline','preparation','reminder','other')),
  starts_at       TEXT NOT NULL,
  ends_at         TEXT,
  location        TEXT NOT NULL DEFAULT '',
  notes           TEXT NOT NULL DEFAULT '',
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_appointments_start ON appointments (starts_at);
CREATE INDEX idx_appointments_app ON appointments (application_id);
