-- CAREER OS – Inbox & Kalender (Phase 4)

-- Verbundene Konten (nur Metadaten; Tokens liegen im Windows Credential Manager)
CREATE TABLE mail_accounts (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  provider      TEXT NOT NULL DEFAULT 'google' CHECK (provider IN ('google')),
  email         TEXT NOT NULL UNIQUE,
  scopes        TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL DEFAULT 'connected' CHECK (status IN ('connected','error')),
  last_error    TEXT NOT NULL DEFAULT '',
  last_sync_at  TEXT,
  last_calendar_sync_at TEXT,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- E-Mails (nur bewerbungsrelevante; Gmail-Abruf ist per Suchfilter eingeschränkt)
CREATE TABLE emails (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id      INTEGER REFERENCES mail_accounts(id) ON DELETE SET NULL,
  source          TEXT NOT NULL DEFAULT 'import' CHECK (source IN ('gmail','import')),
  external_id     TEXT NOT NULL DEFAULT '',     -- Gmail-ID bzw. Message-ID
  thread_id       TEXT NOT NULL DEFAULT '',
  message_id      TEXT NOT NULL DEFAULT '',     -- RFC 5322 Message-ID (für Antworten)
  from_addr       TEXT NOT NULL DEFAULT '',
  from_name       TEXT NOT NULL DEFAULT '',
  to_addr         TEXT NOT NULL DEFAULT '',
  subject         TEXT NOT NULL DEFAULT '',
  body            TEXT NOT NULL DEFAULT '',
  received_at     TEXT NOT NULL,
  attachments     TEXT NOT NULL DEFAULT '[]',   -- JSON [{name, mime, size}] – nur Metadaten
  category        TEXT NOT NULL DEFAULT 'other'
                  CHECK (category IN ('invitation','rejection','confirmation','request','offer','job_alert','other')),
  category_source TEXT NOT NULL DEFAULT 'rule' CHECK (category_source IN ('rule','manual')),
  confidence      REAL,
  reasons         TEXT NOT NULL DEFAULT '[]',   -- JSON: Begründung der Klassifikation/Zuordnung
  application_id  INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  assign_source   TEXT NOT NULL DEFAULT '' CHECK (assign_source IN ('','rule','manual')),
  is_read         INTEGER NOT NULL DEFAULT 0,
  archived        INTEGER NOT NULL DEFAULT 0,
  handled         INTEGER NOT NULL DEFAULT 0,   -- Vorschläge erledigt/verworfen
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE UNIQUE INDEX idx_emails_ext ON emails (source, external_id) WHERE external_id <> '';
CREATE INDEX idx_emails_list ON emails (archived, received_at DESC);
CREATE INDEX idx_emails_app ON emails (application_id);

-- Antwortentwürfe: Versand nur nach Freigabe (draft → approved → sent)
CREATE TABLE email_drafts (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  application_id    INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  reply_to_email_id INTEGER REFERENCES emails(id) ON DELETE SET NULL,
  to_addr           TEXT NOT NULL DEFAULT '',
  subject           TEXT NOT NULL DEFAULT '',
  body              TEXT NOT NULL DEFAULT '',
  status            TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','approved','sent','failed')),
  error             TEXT NOT NULL DEFAULT '',
  approved_at       TEXT,
  sent_at           TEXT,
  created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_drafts_email ON email_drafts (reply_to_email_id);

-- Sync-Historie (E-Mail und Kalender)
CREATE TABLE sync_runs (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id   INTEGER REFERENCES mail_accounts(id) ON DELETE SET NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('mail','calendar','import')),
  trigger      TEXT NOT NULL DEFAULT 'manual' CHECK (trigger IN ('manual','auto','import')),
  status       TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running','ok','error')),
  fetched      INTEGER NOT NULL DEFAULT 0,
  new_count    INTEGER NOT NULL DEFAULT 0,
  message      TEXT NOT NULL DEFAULT '',
  started_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  finished_at  TEXT
);

-- Kalender: Herkunft, Vorbereitung, Erinnerung, Verknüpfung mit E-Mail und Google
ALTER TABLE appointments ADD COLUMN source TEXT NOT NULL DEFAULT 'local' CHECK (source IN ('local','email','ics','google'));
ALTER TABLE appointments ADD COLUMN external_id TEXT NOT NULL DEFAULT '';
ALTER TABLE appointments ADD COLUMN all_day INTEGER NOT NULL DEFAULT 0;
ALTER TABLE appointments ADD COLUMN prep_minutes INTEGER CHECK (prep_minutes IS NULL OR prep_minutes BETWEEN 0 AND 1440);
ALTER TABLE appointments ADD COLUMN reminder_minutes INTEGER CHECK (reminder_minutes IS NULL OR reminder_minutes BETWEEN 0 AND 10080);
ALTER TABLE appointments ADD COLUMN email_id INTEGER REFERENCES emails(id) ON DELETE SET NULL;
ALTER TABLE appointments ADD COLUMN google_event_id TEXT NOT NULL DEFAULT '';
ALTER TABLE appointments ADD COLUMN synced_at TEXT;
-- Termine aus dem Google-Kalender, die nicht aus CAREER OS stammen: nur für Konfliktprüfung/Anzeige
ALTER TABLE appointments ADD COLUMN read_only INTEGER NOT NULL DEFAULT 0;
CREATE INDEX idx_appointments_ext ON appointments (source, external_id);
