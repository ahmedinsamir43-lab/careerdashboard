-- CAREER OS – eigene Lebensläufe und Anschreiben als PDF-Anlage (z. B. extern erstellt) für die
-- Bewerbungsmappe: Anlagearten 'cover_letter' und 'cv' (Tabellen-Neuaufbau wegen CHECK).

CREATE TABLE attachments_new (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  title           TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  kind            TEXT NOT NULL DEFAULT 'certificate'
                  CHECK (kind IN ('cover_letter','cv','certificate','reference','transcript','other')),
  application_id  INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  file_name       TEXT NOT NULL DEFAULT '',
  pages           INTEGER NOT NULL CHECK (pages >= 1),
  size            INTEGER NOT NULL CHECK (size > 0),
  data            BLOB NOT NULL,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT INTO attachments_new (id, title, kind, application_id, file_name, pages, size, data, created_at)
  SELECT id, title, kind, application_id, file_name, pages, size, data, created_at FROM attachments;
DROP TABLE attachments;
ALTER TABLE attachments_new RENAME TO attachments;
CREATE INDEX idx_attachments_app ON attachments (application_id);
