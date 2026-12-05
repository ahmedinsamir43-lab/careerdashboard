-- CAREER OS – Document Studio (Phase 2)

-- Importierte LaTeX-Vorlagen (eingebaute Vorlagen liegen im Code, nicht in der DB)
CREATE TABLE templates (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL DEFAULT 'cv' CHECK (kind IN ('cv','cover_letter','motivation','project_profile','any')),
  engine      TEXT NOT NULL DEFAULT 'pdflatex' CHECK (engine IN ('pdflatex','xelatex','lualatex')),
  preamble    TEXT NOT NULL,              -- alles vor \begin{document}
  mapping     TEXT NOT NULL DEFAULT '{}', -- JSON: visuelle Komponente -> LaTeX-Makro
  notes       TEXT NOT NULL DEFAULT '',
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE documents (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  title            TEXT NOT NULL,
  kind             TEXT NOT NULL CHECK (kind IN ('cv','cover_letter','motivation','project_profile')),
  application_id   INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  is_master        INTEGER NOT NULL DEFAULT 0,
  parent_id        INTEGER REFERENCES documents(id) ON DELETE SET NULL,
  -- visual: Dokumentenmodell ist führend; latex: freies LaTeX-Projekt (Quelltext führend)
  mode             TEXT NOT NULL DEFAULT 'visual' CHECK (mode IN ('visual','latex')),
  model            TEXT NOT NULL DEFAULT '{}',   -- JSON-Dokumentenmodell
  latex_source     TEXT NOT NULL DEFAULT '',     -- nur im Modus 'latex' führend
  -- Importierte Projekte werden erst nach ausdrücklicher Freigabe kompiliert
  trusted          INTEGER NOT NULL DEFAULT 1,
  last_compiled_at TEXT,
  last_compile_ok  INTEGER,
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_documents_app ON documents (application_id);
CREATE INDEX idx_documents_kind ON documents (kind, is_master);

CREATE TABLE document_versions (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  document_id  INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  label        TEXT NOT NULL DEFAULT '',
  model        TEXT NOT NULL,
  latex        TEXT NOT NULL DEFAULT '',
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_versions_doc ON document_versions (document_id, created_at);

-- Bilder (Bewerbungsfoto) und Projektdateien (ZIP-Import) eines Dokuments
CREATE TABLE document_assets (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  document_id  INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  name         TEXT NOT NULL,     -- relativer Pfad im Kompilierverzeichnis, validiert
  mime         TEXT NOT NULL,
  size         INTEGER NOT NULL,
  data         BLOB NOT NULL,
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (document_id, name)
);
