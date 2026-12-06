-- CAREER OS – Bewerbungsmappe (Phase 7): Anlagen (z. B. Zeugnisse als PDF) und Zusammenstellungen
-- aus Dokumenten und Anlagen, die zu einer PDF-Datei zusammengefügt werden.

CREATE TABLE attachments (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  title           TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  kind            TEXT NOT NULL DEFAULT 'certificate' CHECK (kind IN ('certificate','reference','transcript','other')),
  -- optional einer Bewerbung zugeordnet; ohne Zuordnung für alle Mappen nutzbar
  application_id  INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  file_name       TEXT NOT NULL DEFAULT '',
  pages           INTEGER NOT NULL CHECK (pages >= 1),
  size            INTEGER NOT NULL CHECK (size > 0),
  data            BLOB NOT NULL,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_attachments_app ON attachments (application_id);

CREATE TABLE bundles (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id  INTEGER REFERENCES applications(id) ON DELETE CASCADE,
  title           TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  -- JSON-Liste [{"type":"document"|"attachment","id":n}], in Rust geprüft
  items           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(items)),
  last_built_at   TEXT,
  pages           INTEGER,
  size            INTEGER,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_bundles_app ON bundles (application_id);
