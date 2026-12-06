-- Phase 6: Interview Center – Unternehmensrecherche (V1), Fragen/STAR/Selbstpräsentation (V2),
-- Simulator-Sitzungen mit Antworten und Auswertung (V3/V4).

-- Recherche je Unternehmen: Quellen (URL, Titel, Art, Abrufzeit, Text-Auszug) und Abschnitte mit
-- wörtlichen Zitaten samt Quellenverweis. Nichts wird erfunden; KI-Zusammenfassung optional und belegt.
CREATE TABLE company_research (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  company_id    INTEGER NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
  status        TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok','partial','error')),
  sources       TEXT NOT NULL DEFAULT '[]',
  sections      TEXT NOT NULL DEFAULT '{}',
  summary       TEXT NOT NULL DEFAULT '{}',
  ai_job_id     INTEGER REFERENCES ai_jobs(id) ON DELETE SET NULL,
  log           TEXT NOT NULL DEFAULT '[]',
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_company_research_company ON company_research (company_id, id);

-- Eigene Quellen (eingefügte Texte/Artikel) je Unternehmen; fließen in jede neue Recherche ein.
CREATE TABLE research_notes (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  company_id    INTEGER NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
  url           TEXT NOT NULL DEFAULT '',
  title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 300),
  text          TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 100000),
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_research_notes_company ON research_notes (company_id);

CREATE TABLE interview_questions (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id INTEGER NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
  category       TEXT NOT NULL CHECK (category IN ('technical','personal','situational','motivation','reverse')),
  question       TEXT NOT NULL CHECK (length(question) BETWEEN 1 AND 500),
  -- Herkunft/Begründung (z. B. „Pflichtanforderung laut Anzeige“, „Lücke laut Matching“)
  hint           TEXT NOT NULL DEFAULT '',
  -- STAR-Antwort (Situation, Aufgabe, Vorgehen, Ergebnis) bzw. freie Antwort
  situation      TEXT NOT NULL DEFAULT '',
  task           TEXT NOT NULL DEFAULT '',
  action         TEXT NOT NULL DEFAULT '',
  result         TEXT NOT NULL DEFAULT '',
  answer         TEXT NOT NULL DEFAULT '',
  experience_id  INTEGER REFERENCES profile_experience(id) ON DELETE SET NULL,
  source         TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('rule','ai','manual')),
  language       TEXT NOT NULL DEFAULT 'de' CHECK (language IN ('de','en')),
  sort_order     INTEGER NOT NULL DEFAULT 0,
  practiced      INTEGER NOT NULL DEFAULT 0 CHECK (practiced >= 0),
  last_score     REAL CHECK (last_score IS NULL OR last_score BETWEEN 0 AND 100),
  created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_interview_questions_app ON interview_questions (application_id, sort_order, id);

-- Selbstpräsentation und Motivation je Bewerbung (vom Nutzer bearbeitbar)
CREATE TABLE interview_preps (
  application_id INTEGER PRIMARY KEY REFERENCES applications(id) ON DELETE CASCADE,
  pitch          TEXT NOT NULL DEFAULT '',
  pitch_en       TEXT NOT NULL DEFAULT '',
  motivation     TEXT NOT NULL DEFAULT '',
  notes          TEXT NOT NULL DEFAULT '',
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE interview_sessions (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id INTEGER REFERENCES applications(id) ON DELETE CASCADE,
  language       TEXT NOT NULL DEFAULT 'de' CHECK (language IN ('de','en')),
  status         TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','done','cancelled')),
  -- geplanter Ablauf: [{question_id, category, question}]
  plan           TEXT NOT NULL DEFAULT '[]',
  position       INTEGER NOT NULL DEFAULT 0,
  -- offene Rückfrage zur aktuellen Frage (leer = keine)
  followup       TEXT NOT NULL DEFAULT '',
  use_ai         INTEGER NOT NULL DEFAULT 0 CHECK (use_ai IN (0,1)),
  summary        TEXT NOT NULL DEFAULT '{}',
  started_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  finished_at    TEXT
);

CREATE TABLE interview_answers (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id     INTEGER NOT NULL REFERENCES interview_sessions(id) ON DELETE CASCADE,
  position       INTEGER NOT NULL,
  kind           TEXT NOT NULL DEFAULT 'main' CHECK (kind IN ('main','followup')),
  question_id    INTEGER REFERENCES interview_questions(id) ON DELETE SET NULL,
  category       TEXT NOT NULL,
  question       TEXT NOT NULL,
  answer         TEXT NOT NULL CHECK (length(answer) <= 20000),
  input_mode     TEXT NOT NULL DEFAULT 'text' CHECK (input_mode IN ('text','voice')),
  duration_s     REAL,
  analysis       TEXT NOT NULL DEFAULT '{}',
  ai_job_id      INTEGER REFERENCES ai_jobs(id) ON DELETE SET NULL,
  created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (session_id, position, kind)
);
