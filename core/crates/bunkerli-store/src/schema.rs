//! Migrations 1 to 6 are those of the Dart store, byte for byte, so a store written by the Flutter
//! apps opens here unchanged. Later ones are this crate's.

/// Which apps may use a store at a given schema version. An app whose own schema is older than
/// `min_writer` may still read if it is not older than `min_reader`; below that it must not open
/// the store at all.
#[derive(Clone, Copy, Debug)]
pub struct Compat {
    pub min_reader: u32,
    pub min_writer: u32,
}

pub(crate) struct Migration {
    pub sql: &'static str,
    pub compat: Compat,
}

pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration { sql: r#"
  CREATE TABLE roots (name TEXT PRIMARY KEY, kind TEXT NOT NULL, confirmed TEXT, local TEXT);
  CREATE TABLE edits (seq INTEGER PRIMARY KEY AUTOINCREMENT, op TEXT NOT NULL, step INTEGER NOT NULL,
                      root TEXT NOT NULL, target TEXT NOT NULL, before TEXT, after TEXT,
                      pushed INTEGER NOT NULL DEFAULT 0);
  CREATE INDEX edits_by_op ON edits (op);
  CREATE TABLE item_status (root TEXT NOT NULL, item TEXT NOT NULL, path TEXT NOT NULL,
                            state TEXT NOT NULL, op TEXT NOT NULL, error TEXT,
                            PRIMARY KEY (root, item));
  CREATE INDEX item_status_by_path ON item_status (root, path);
  CREATE TABLE operations (id TEXT PRIMARY KEY, kind TEXT NOT NULL, spec TEXT NOT NULL,
                           parent TEXT, user_level INTEGER NOT NULL, priority INTEGER NOT NULL,
                           state TEXT NOT NULL, closed INTEGER NOT NULL,
                           created_at INTEGER NOT NULL, finished_seq INTEGER, error TEXT);
  CREATE INDEX operations_by_parent ON operations (parent);
  CREATE INDEX operations_by_state ON operations (state);
  CREATE TABLE steps (op TEXT NOT NULL, idx INTEGER NOT NULL, spec TEXT NOT NULL, state TEXT NOT NULL,
                      attempts INTEGER NOT NULL, not_before INTEGER, wait TEXT, error TEXT,
                      ordered INTEGER NOT NULL DEFAULT 0,
                      PRIMARY KEY (op, idx));
  CREATE INDEX steps_by_state ON steps (state);
  CREATE INDEX steps_by_order ON steps (ordered, state);
  CREATE TABLE vars (op TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (op, name));
  CREATE TABLE projections (name TEXT PRIMARY KEY, version INTEGER NOT NULL, root TEXT NOT NULL,
                            head TEXT NOT NULL, position TEXT);
  "#, compat: Compat { min_reader: 1, min_writer: 1 } },
    Migration { sql: r#"
  CREATE INDEX operations_finish_sequence ON operations (finished_seq);
  ALTER TABLE steps ADD COLUMN deps TEXT;
  ALTER TABLE steps ADD COLUMN remaining INTEGER NOT NULL DEFAULT 0;
  ALTER TABLE steps ADD COLUMN kind TEXT;
  ALTER TABLE steps ADD COLUMN lane TEXT;
  ALTER TABLE steps ADD COLUMN op_rowid INTEGER;
  ALTER TABLE steps ADD COLUMN priority INTEGER NOT NULL DEFAULT 0;
  ALTER TABLE steps ADD COLUMN after_children INTEGER NOT NULL DEFAULT 0;
  CREATE INDEX steps_ready ON steps (lane, state, remaining, op_rowid, idx);
  CREATE INDEX steps_resource_ready ON steps (lane, state, remaining, priority DESC, op_rowid, idx);
  CREATE TABLE step_deps (op TEXT NOT NULL, step INTEGER NOT NULL, dependency INTEGER NOT NULL,
                          PRIMARY KEY (op, step, dependency));
  CREATE INDEX step_dependents ON step_deps (op, dependency, step);
  CREATE TABLE step_touches (op TEXT NOT NULL, step INTEGER NOT NULL, path_key TEXT NOT NULL,
                            exact INTEGER NOT NULL, op_rowid INTEGER NOT NULL,
                            PRIMARY KEY (op, step, path_key));
  CREATE INDEX touch_blockers ON step_touches (path_key, exact, op_rowid);
  CREATE INDEX touch_descendants ON step_touches (path_key, op_rowid);
  CREATE TRIGGER step_completed AFTER UPDATE OF state ON steps
  WHEN NEW.state = 'done' AND OLD.state != 'done'
  BEGIN
    UPDATE steps SET remaining = remaining - 1
      WHERE op = NEW.op AND idx IN (
        SELECT step FROM step_deps WHERE op = NEW.op AND dependency = NEW.idx);
    DELETE FROM step_touches WHERE op = NEW.op AND step = NEW.idx;
  END;
  "#, compat: Compat { min_reader: 2, min_writer: 2 } },
    Migration { sql: r#"
  CREATE INDEX steps_op_state ON steps (op, state);
  CREATE INDEX operations_parent_state ON operations (parent, state);
  CREATE INDEX steps_retry_time ON steps (not_before, op) WHERE state = 'pending' AND not_before IS NOT NULL;
  "#, compat: Compat { min_reader: 3, min_writer: 3 } },
    Migration { sql: r#"
  ALTER TABLE steps ADD COLUMN has_touches INTEGER NOT NULL DEFAULT 1;
  DROP INDEX steps_by_order;
  DROP INDEX steps_ready;
  DROP INDEX steps_resource_ready;
  CREATE INDEX steps_ready ON steps (lane, op_rowid, idx)
    WHERE state = 'pending' AND remaining = 0;
  CREATE INDEX steps_resource_ready ON steps (lane, priority DESC, op_rowid, idx)
    WHERE state = 'pending' AND remaining = 0;
  "#, compat: Compat { min_reader: 4, min_writer: 4 } },
    Migration { sql: r#"
  CREATE INDEX steps_unfinished ON steps (op, idx) WHERE state != 'done';
  CREATE INDEX operations_unfinished ON operations (id) WHERE state NOT IN ('pushed', 'discarded');
  "#, compat: Compat { min_reader: 5, min_writer: 5 } },
    Migration { sql: r#"
  CREATE INDEX vars_by_name ON vars (name);
  "#, compat: Compat { min_reader: 6, min_writer: 6 } },
    Migration {
        sql: r#"
  CREATE TABLE change_log (seq INTEGER PRIMARY KEY AUTOINCREMENT, origin TEXT NOT NULL, changes TEXT NOT NULL);
  "#,
        compat: Compat { min_reader: 6, min_writer: 7 },
    },
    // Each app runs only the operations of its own folder; work queued before this is given the
    // folder its edits are in (a batch takes its children's), and anything left over goes to
    // whichever app leads first.
    Migration {
        sql: r#"
  ALTER TABLE operations ADD COLUMN scope TEXT;
  UPDATE operations SET scope = (
    SELECT json_extract(e.target, '$.v[0]') FROM edits e
    WHERE e.op = operations.id AND json_extract(e.target, '$.t') = 'path'
      AND json_extract(e.target, '$.v[0]') IN ('Files', 'Photos') LIMIT 1)
  WHERE state NOT IN ('pushed', 'discarded');
  UPDATE operations SET scope = (
    SELECT c.scope FROM operations c WHERE c.parent = operations.id AND c.scope IS NOT NULL LIMIT 1)
  WHERE scope IS NULL AND state NOT IN ('pushed', 'discarded');
  UPDATE operations SET scope = (SELECT p.scope FROM operations p WHERE p.id = operations.parent)
  WHERE scope IS NULL AND parent IS NOT NULL AND state NOT IN ('pushed', 'discarded');
  "#,
        compat: Compat { min_reader: 6, min_writer: 8 },
    },
];
