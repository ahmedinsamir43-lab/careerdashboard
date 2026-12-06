-- Phase 7: gemessene aktive Bearbeitungszeit je Tag und Bereich (nur lokal, für Business Impact B2).
-- Gezählt wird nur bei sichtbarem, fokussiertem Fenster mit Eingaben in den letzten 60 s.
CREATE TABLE activity_log (
  day      TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  area     TEXT NOT NULL CHECK (area IN ('dashboard','applications','discovery','profile','documents','inbox',
                                         'interview','calendar','workflows','analytics','settings','portfolio')),
  seconds  INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
  PRIMARY KEY (day, area)
) WITHOUT ROWID;
