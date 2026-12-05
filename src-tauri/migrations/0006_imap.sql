-- CAREER OS – IMAP/SMTP-Konten (GMX, WEB.DE): Anbieter „imap“ und E-Mail-Quelle „imap“.
-- SQLite kann CHECK-Constraints nicht ändern → Tabellen neu aufbauen (Fremdschlüssel sind während
-- der Migration ausgeschaltet und werden danach mit foreign_key_check geprüft, siehe db/migrations.rs).

CREATE TABLE mail_accounts_new (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  provider      TEXT NOT NULL DEFAULT 'google' CHECK (provider IN ('google','imap')),
  email         TEXT NOT NULL UNIQUE,
  scopes        TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL DEFAULT 'connected' CHECK (status IN ('connected','error')),
  last_error    TEXT NOT NULL DEFAULT '',
  last_sync_at  TEXT,
  last_calendar_sync_at TEXT,
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  -- nur IMAP: feste Anbieter-Vorgabe (keine freien Hosts), Abrufstand
  preset        TEXT NOT NULL DEFAULT '' CHECK (preset IN ('','gmx','gmx_com','webde')),
  imap_uidvalidity INTEGER,
  imap_last_uid INTEGER NOT NULL DEFAULT 0
);
INSERT INTO mail_accounts_new (id, provider, email, scopes, status, last_error, last_sync_at, last_calendar_sync_at, created_at)
  SELECT id, provider, email, scopes, status, last_error, last_sync_at, last_calendar_sync_at, created_at FROM mail_accounts;
DROP TABLE mail_accounts;
ALTER TABLE mail_accounts_new RENAME TO mail_accounts;

CREATE TABLE emails_new (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id      INTEGER REFERENCES mail_accounts(id) ON DELETE SET NULL,
  source          TEXT NOT NULL DEFAULT 'import' CHECK (source IN ('gmail','imap','import')),
  external_id     TEXT NOT NULL DEFAULT '',
  thread_id       TEXT NOT NULL DEFAULT '',
  message_id      TEXT NOT NULL DEFAULT '',
  from_addr       TEXT NOT NULL DEFAULT '',
  from_name       TEXT NOT NULL DEFAULT '',
  to_addr         TEXT NOT NULL DEFAULT '',
  subject         TEXT NOT NULL DEFAULT '',
  body            TEXT NOT NULL DEFAULT '',
  received_at     TEXT NOT NULL,
  attachments     TEXT NOT NULL DEFAULT '[]',
  category        TEXT NOT NULL DEFAULT 'other'
                  CHECK (category IN ('invitation','rejection','confirmation','request','offer','job_alert','other')),
  category_source TEXT NOT NULL DEFAULT 'rule' CHECK (category_source IN ('rule','manual')),
  confidence      REAL,
  reasons         TEXT NOT NULL DEFAULT '[]',
  application_id  INTEGER REFERENCES applications(id) ON DELETE SET NULL,
  assign_source   TEXT NOT NULL DEFAULT '' CHECK (assign_source IN ('','rule','manual')),
  is_read         INTEGER NOT NULL DEFAULT 0,
  archived        INTEGER NOT NULL DEFAULT 0,
  handled         INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT INTO emails_new SELECT id, account_id, source, external_id, thread_id, message_id, from_addr, from_name, to_addr, subject, body, received_at,
  attachments, category, category_source, confidence, reasons, application_id, assign_source, is_read, archived, handled, created_at FROM emails;
DROP TABLE emails;
ALTER TABLE emails_new RENAME TO emails;
CREATE UNIQUE INDEX idx_emails_ext ON emails (source, external_id) WHERE external_id <> '';
CREATE INDEX idx_emails_list ON emails (archived, received_at DESC);
CREATE INDEX idx_emails_app ON emails (application_id);
