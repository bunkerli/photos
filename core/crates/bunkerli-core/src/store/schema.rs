pub const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE roots (name TEXT PRIMARY KEY, kind TEXT NOT NULL, confirmed TEXT, local TEXT);
    CREATE TABLE nodes (hash TEXT PRIMARY KEY, plain BLOB NOT NULL, pushed INTEGER NOT NULL,
                        last_used INTEGER NOT NULL, bytes INTEGER NOT NULL);
    CREATE INDEX nodes_by_use ON nodes (pushed, last_used);
    CREATE TABLE local_blobs (hash TEXT PRIMARY KEY, size INTEGER NOT NULL, op TEXT NOT NULL);
    CREATE TABLE edits (seq INTEGER PRIMARY KEY AUTOINCREMENT, op TEXT NOT NULL, step INTEGER NOT NULL,
                        root TEXT NOT NULL, target TEXT NOT NULL, before TEXT, after TEXT,
                        pushed INTEGER NOT NULL DEFAULT 0);
    CREATE INDEX edits_by_op ON edits (op);
    CREATE TABLE item_status (root TEXT NOT NULL, item TEXT NOT NULL, path TEXT NOT NULL,
                              state TEXT NOT NULL, op TEXT NOT NULL, error TEXT,
                              PRIMARY KEY (root, item));
    CREATE INDEX item_status_by_path ON item_status (root, path);
    ",
    "
    CREATE TABLE operations (id TEXT PRIMARY KEY, kind TEXT NOT NULL, spec TEXT NOT NULL,
                             parent TEXT, user_level INTEGER NOT NULL, priority INTEGER NOT NULL,
                             state TEXT NOT NULL, closed INTEGER NOT NULL,
                             created_at INTEGER NOT NULL, finished_seq INTEGER, error TEXT);
    CREATE INDEX operations_by_parent ON operations (parent);
    CREATE INDEX operations_by_state ON operations (state);
    CREATE TABLE steps (op TEXT NOT NULL, idx INTEGER NOT NULL, spec TEXT NOT NULL, state TEXT NOT NULL,
                        attempts INTEGER NOT NULL, not_before INTEGER, wait TEXT, error TEXT,
                        PRIMARY KEY (op, idx));
    CREATE INDEX steps_by_state ON steps (state);
    CREATE TABLE vars (op TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (op, name));
    ",
    "
    ALTER TABLE local_blobs ADD COLUMN uploaded INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE steps ADD COLUMN ordered INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX steps_by_order ON steps (ordered, state);
    ",
    "
    CREATE TABLE projections (name TEXT PRIMARY KEY, version INTEGER NOT NULL, root TEXT NOT NULL,
                              head TEXT NOT NULL, position TEXT);
    ",
    "
    DROP TABLE IF EXISTS roots;
    DROP TABLE IF EXISTS edits;
    DROP TABLE IF EXISTS item_status;
    DROP TABLE IF EXISTS operations;
    DROP TABLE IF EXISTS steps;
    DROP TABLE IF EXISTS vars;
    DROP TABLE IF EXISTS projections;
    ",
    "
    CREATE TABLE writer_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE writer_edits (seq INTEGER PRIMARY KEY AUTOINCREMENT, op TEXT NOT NULL, edit TEXT NOT NULL);
    CREATE TABLE writer_settled (epoch INTEGER NOT NULL, path TEXT NOT NULL);
    CREATE INDEX writer_settled_by_epoch ON writer_settled (epoch);
    CREATE TABLE writer_ids (id TEXT PRIMARY KEY, path TEXT NOT NULL);
    ",
    "
    CREATE INDEX local_blobs_by_op ON local_blobs (op, uploaded, size);
    CREATE INDEX local_blobs_unsent ON local_blobs (uploaded, op);
    ",
    "
    ALTER TABLE local_blobs ADD COLUMN batch TEXT;
    CREATE INDEX local_blobs_by_batch ON local_blobs (batch, uploaded, size);
    ",
];
