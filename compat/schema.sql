-- Bruh-Kompatibilitätsdatenbank (SQLite)
-- Keine Titel- oder Key-Daten einchecken: nur Status und Beobachtungen.

CREATE TABLE IF NOT EXISTS profiles (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    cpu_family  TEXT NOT NULL,
    gpu_arch    TEXT NOT NULL,
    memory_mb   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS titles (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    profile     TEXT NOT NULL REFERENCES profiles(name),
    status      TEXT NOT NULL CHECK (status IN
                ('not_tested','boots','menu','gameplay','playable','broken')),
    build       TEXT,
    notes       TEXT,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS titles_status_idx ON titles(status);
