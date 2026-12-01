use super::*;
use tempfile::tempdir;

#[test]
fn open_memory_has_all_tables() {
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for expected in [
        "block_events",
        "blocks",
        "events",
        "jira_tickets",
        "sessions",
    ] {
        assert!(
            tables.contains(&expected.to_string()),
            "missing table {expected}; got {tables:?}"
        );
    }
}

#[test]
fn migrate_is_idempotent() {
    let conn = open_memory().unwrap();
    migrate(&conn).unwrap();
    migrate(&conn).unwrap();
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn on_disk_open_enables_wal() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("w.db");
    let conn = open(&db).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
}

#[test]
fn migrate_adds_is_personal_to_legacy_blocks_table() {
    // Simulate a v3 DB: create a blocks table without is_personal,
    // stamp user_version = 3, then run migrate() and assert the
    // column appears.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            jira_issue TEXT,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL,
            description TEXT,
            estimated_by TEXT,
            flagged INTEGER NOT NULL DEFAULT 0,
            tempo_worklog_id TEXT,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 3).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(blocks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"is_personal".to_string()),
        "is_personal missing after migrate; got {cols:?}"
    );
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn schema_version_is_bumped_for_exported_at_migration() {
    // B22. `exported_at` landed at v8, so the schema can never be
    // older than that. A `>=` floor rather than an equality keeps the
    // test meaningful without having to be edited by every later
    // migration (the billing registry took it to v9).
    let conn = open_memory().unwrap();
    let v = current_version(&conn).unwrap();
    assert!(
        v >= 8,
        "exported_at shipped in schema v8; got v{v} — did SCHEMA_VERSION regress?"
    );
    assert_eq!(v, SCHEMA_VERSION, "a fresh db is stamped current");
}

#[test]
fn fresh_db_blocks_table_has_exported_at_column() {
    // B22.
    let conn = open_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(blocks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"exported_at".to_string()),
        "fresh db must have blocks.exported_at; got {cols:?}"
    );
}

#[test]
fn migrate_adds_exported_at_to_legacy_blocks_table_and_backfills_null() {
    // B22. Simulate a pre-exported_at DB: create a blocks table
    // without exported_at (but with every column that shipped
    // before this slice), insert a row, then run migrate() and
    // assert the column appears with NULL for the pre-existing row.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            jira_issue TEXT,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL,
            description TEXT,
            estimated_by TEXT,
            flagged INTEGER NOT NULL DEFAULT 0,
            tempo_worklog_id TEXT,
            is_personal INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO blocks (day, started_at, ended_at, duration_seconds)
         VALUES ('2026-04-18', '2026-04-18T09:00:00+00:00', '2026-04-18T09:30:00+00:00', 1800)",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 7).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(blocks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"exported_at".to_string()),
        "exported_at missing after migrate; got {cols:?}"
    );

    let exported_at: Option<String> = conn
        .query_row("SELECT exported_at FROM blocks LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(
        exported_at.is_none(),
        "pre-existing rows must backfill to NULL"
    );
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn migrate_adds_described_seconds_to_legacy_blocks_table() {
    // Simulate a pre-described_seconds DB: a blocks table with every
    // column that shipped before this slice, insert a row, then run
    // migrate() and assert the column appears with NULL for it.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            jira_issue TEXT,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL,
            description TEXT,
            estimated_by TEXT,
            flagged INTEGER NOT NULL DEFAULT 0,
            tempo_worklog_id TEXT,
            is_personal INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 0,
            exported_at TEXT,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO blocks (day, started_at, ended_at, duration_seconds)
         VALUES ('2026-04-18', '2026-04-18T09:00:00+00:00', '2026-04-18T09:30:00+00:00', 1800)",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 15).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(blocks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"described_seconds".to_string()),
        "described_seconds missing after migrate; got {cols:?}"
    );

    let described_seconds: Option<i64> = conn
        .query_row("SELECT described_seconds FROM blocks LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(
        described_seconds.is_none(),
        "pre-existing rows must backfill to NULL"
    );
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn meta_table_exists_and_schema_version_is_10() {
    // B22. The pruner's latch lives in a new generic `meta` table
    // (slice 002-billing-cycle-pruner §4), and the billing merge's
    // registry tables took the schema to v9 — this feature bumps it
    // to v10. A `>=` floor (like the exported_at test) keeps this
    // meaningful without an edit on every later migration — routing
    // took it to v11.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.contains(&"meta".to_string()),
        "missing meta table; got {tables:?}"
    );
    let v = current_version(&conn).unwrap();
    assert!(v >= 10, "meta table shipped at v10; got v{v}");
}

#[test]
fn routing_rules_table_exists_and_schema_version_is_11() {
    // Spec 003 T001: browser/Slack event routing needs a rules table
    // and takes the schema to v11.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.contains(&"routing_rules".to_string()),
        "missing routing_rules table; got {tables:?}"
    );
    // `>=` floor, not `==`: overlap_allocations took it to v12 — see
    // the `overlap_allocations_table_exists...` test below.
    assert!(current_version(&conn).unwrap() >= 11);
}

#[test]
fn fresh_db_events_table_has_routing_columns() {
    // Spec 003 T001.
    let conn = open_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(events)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for expected in ["container", "label_origin", "label_confidence"] {
        assert!(
            cols.contains(&expected.to_string()),
            "fresh db must have events.{expected}; got {cols:?}"
        );
    }
}

#[test]
fn migrate_adds_routing_columns_to_legacy_events_table_and_backfills_null() {
    // Spec 003 T001. Simulate a pre-v11 DB: an events table without
    // container/label_origin/label_confidence, insert a row, then run
    // migrate() and assert the columns appear with NULL for the
    // pre-existing row.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            source TEXT NOT NULL,
            source_id TEXT NOT NULL,
            started_at TEXT NOT NULL,
            ended_at TEXT,
            duration_seconds INTEGER,
            title TEXT NOT NULL,
            details TEXT,
            repo TEXT,
            project_path TEXT,
            jira_issue TEXT,
            session_id TEXT,
            tempo_worklog_id TEXT,
            raw_json TEXT,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            UNIQUE(source, source_id)
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO events (source, source_id, started_at, title)
         VALUES ('github', 'abc', '2026-04-18T09:00:00+00:00', 'a commit')",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 10).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(events)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for expected in ["container", "label_origin", "label_confidence"] {
        assert!(
            cols.contains(&expected.to_string()),
            "events.{expected} missing after migrate; got {cols:?}"
        );
    }

    let container: Option<String> = conn
        .query_row("SELECT container FROM events LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(
        container.is_none(),
        "pre-existing rows must backfill to NULL"
    );
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn overlap_allocations_table_exists_and_schema_version_is_12() {
    // Overlap-split UI: the owner's manual share of an overlap window,
    // read back by infer_allocations. Takes the schema to v12.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.contains(&"overlap_allocations".to_string()),
        "missing overlap_allocations table; got {tables:?}"
    );
    // `>=` floor, not `==`: spec 005's tenant tables took it to v13 —
    // see the `billing_tenant_tables_exist...` test below.
    assert!(current_version(&conn).unwrap() >= 12);
}

#[test]
fn billing_tenant_tables_exist_and_schema_version_is_13() {
    // Spec 005 T001: multi-tenant infra folders need tenant roots,
    // tenant links and hand-set customer shares tables. Takes the
    // schema to v13.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for expected in [
        "billing_tenant_roots",
        "billing_tenant_links",
        "block_customer_shares",
    ] {
        assert!(
            tables.contains(&expected.to_string()),
            "missing {expected} table; got {tables:?}"
        );
    }
    // `>=` floor, not `==`: spec 006's deildir + change-log tables took
    // it to v14 — see the `deildir_and_change_log_tables_exist...` test
    // below.
    assert!(current_version(&conn).unwrap() >= 13);
}

#[test]
fn deildir_and_change_log_tables_exist_and_schema_version_is_14() {
    // Spec 006 T001: a per-customer deildir list, the resolution
    // snapshot used to detect automatic changes, and the change log
    // itself. Takes the schema to v14.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for expected in [
        "billing_deildir",
        "block_resolution_snapshots",
        "block_changes",
    ] {
        assert!(
            tables.contains(&expected.to_string()),
            "missing {expected} table; got {tables:?}"
        );
    }
    // `>=` floor, not `==`: spec 006's events.elsewhere and
    // billing_line_texts (T001) took it to v15 — see the
    // `billing_line_texts_table_exists...` test above.
    assert!(current_version(&conn).unwrap() >= 14);
}

#[test]
fn fresh_db_block_customer_shares_has_rows_json_column() {
    // Spec 006 T001.
    let conn = open_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(block_customer_shares)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"rows_json".to_string()),
        "fresh db must have block_customer_shares.rows_json; got {cols:?}"
    );
}

#[test]
fn migrate_adds_rows_json_to_legacy_block_customer_shares_table_and_backfills_null() {
    // Spec 006 T001. Simulate a pre-v14 block_customer_shares: no
    // rows_json column, insert a v1 row, then run migrate() and assert
    // the column appears with NULL for the pre-existing row.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE block_customer_shares (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            started_at TEXT NOT NULL,
            shares TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            UNIQUE(day, started_at)
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO block_customer_shares (day, started_at, shares)
         VALUES ('2026-04-18', '2026-04-18T09:00:00+00:00', '{\"Sjúkra\":1.0}')",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 13).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(block_customer_shares)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"rows_json".to_string()),
        "rows_json missing after migrate; got {cols:?}"
    );

    let rows_json: Option<String> = conn
        .query_row(
            "SELECT rows_json FROM block_customer_shares LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        rows_json.is_none(),
        "pre-existing rows must backfill to NULL"
    );
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn v14_seeds_deildir_from_pins() {
    // FR-14 (B14): a folder pinned to a customer and a Verkefni
    // becomes that customer's deild on upgrade. Simulate a pre-v14 db
    // with a billing_folder_map pin and no billing_deildir table yet.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE billing_folder_map (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder TEXT NOT NULL UNIQUE,
            customer TEXT,
            verkefni TEXT,
            billable INTEGER NOT NULL DEFAULT 1,
            multi_tenant INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO billing_folder_map (folder, customer, verkefni)
         VALUES ('sjukra', 'Sjúkra', 'Rekstur')",
        [],
    )
    .unwrap();
    // A shared folder (no verkefni) must not seed a blank-named deild.
    conn.execute(
        "INSERT INTO billing_folder_map (folder, customer, verkefni)
         VALUES ('genai-infra', NULL, NULL)",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 13).unwrap();

    migrate(&conn).unwrap();

    let deildir: Vec<(String, String)> = conn
        .prepare("SELECT customer, name FROM billing_deildir ORDER BY customer, name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(deildir, vec![("Sjúkra".to_string(), "Rekstur".to_string())]);

    // Idempotent: running migrate again must not duplicate the seed
    // or error on the UNIQUE(customer, name) constraint.
    migrate(&conn).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM billing_deildir", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);

    // A seeded deild the Owner deletes stays deleted on the next open.
    conn.execute("DELETE FROM billing_deildir", []).unwrap();
    migrate(&conn).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM billing_deildir", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn fresh_db_billing_folder_map_has_multi_tenant_column() {
    // Spec 005 T001.
    let conn = open_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(billing_folder_map)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"multi_tenant".to_string()),
        "fresh db must have billing_folder_map.multi_tenant; got {cols:?}"
    );
}

#[test]
fn migrate_adds_multi_tenant_to_legacy_billing_folder_map_table_and_backfills_zero() {
    // Spec 005 T001. Simulate a pre-v13 billing_folder_map: no
    // multi_tenant column, insert a row, then run migrate() and assert
    // the column appears defaulting to 0 for the pre-existing row.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE billing_folder_map (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder TEXT NOT NULL UNIQUE,
            customer TEXT,
            verkefni TEXT,
            billable INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO billing_folder_map (folder, customer) VALUES ('sjukra', 'Sjúkra')",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 12).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(billing_folder_map)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"multi_tenant".to_string()),
        "multi_tenant missing after migrate; got {cols:?}"
    );

    let multi_tenant: i64 = conn
        .query_row(
            "SELECT multi_tenant FROM billing_folder_map LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(multi_tenant, 0, "pre-existing rows must backfill to 0");
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn fresh_db_events_table_has_elsewhere_column() {
    // Spec 006 T001 (D-07): "done elsewhere" flag on events.
    let conn = open_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(events)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"elsewhere".to_string()),
        "fresh db must have events.elsewhere; got {cols:?}"
    );
}

#[test]
fn migrate_adds_elsewhere_to_legacy_events_table_and_backfills_zero() {
    // Spec 006 T001. Simulate a pre-v15 events table without `elsewhere`,
    // insert a row, then run migrate() and assert the column appears
    // defaulting to 0 for the pre-existing row.
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            source TEXT NOT NULL,
            source_id TEXT NOT NULL,
            started_at TEXT NOT NULL,
            ended_at TEXT,
            duration_seconds INTEGER,
            title TEXT NOT NULL,
            details TEXT,
            repo TEXT,
            project_path TEXT,
            jira_issue TEXT,
            session_id TEXT,
            tempo_worklog_id TEXT,
            raw_json TEXT,
            container TEXT,
            label_origin TEXT,
            label_confidence REAL,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            UNIQUE(source, source_id)
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO events (source, source_id, started_at, title)
         VALUES ('github', 'abc', '2026-04-18T09:00:00+00:00', 'a commit')",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 14).unwrap();

    migrate(&conn).unwrap();

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(events)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        cols.contains(&"elsewhere".to_string()),
        "events.elsewhere missing after migrate; got {cols:?}"
    );

    let elsewhere: i64 = conn
        .query_row("SELECT elsewhere FROM events LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(elsewhere, 0, "pre-existing rows must backfill to 0");
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn billing_line_texts_table_exists_and_schema_version_is_15() {
    // Spec 006 T001: one generated/manual text per billing line
    // (day, folder, customer). Takes the schema to v15.
    let conn = open_memory().unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.contains(&"billing_line_texts".to_string()),
        "missing billing_line_texts table; got {tables:?}"
    );
    // `>=` floor (like the exported_at test) rather than equality, so this
    // stays meaningful without an edit on every later migration.
    assert!(current_version(&conn).unwrap() >= 15);
}

#[test]
fn billing_line_texts_rejects_an_origin_outside_the_check_constraint() {
    // Spec 006 T001: origin is CHECK(origin IN ('generated','manual')).
    let conn = open_memory().unwrap();
    conn.execute(
        "INSERT INTO billing_line_texts (day, folder, customer, text, origin, updated_at)
         VALUES ('2026-09-25', 'vitinn-infra', 'Sjúkra', 'text', 'guessed', '2026-09-25T09:00:00Z')",
        [],
    )
    .expect_err("an origin outside ('generated','manual') must be rejected");
}

#[test]
fn billing_line_texts_accepts_generated_and_manual_rows_keyed_by_day_folder_customer() {
    // Spec 006 T001.
    let conn = open_memory().unwrap();
    conn.execute(
        "INSERT INTO billing_line_texts (day, folder, customer, text, origin, updated_at)
         VALUES ('2026-09-25', 'vitinn-infra', 'Sjúkra', 'Unnið að innviðum.', 'generated', '2026-09-25T09:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO billing_line_texts (day, folder, customer, text, origin, updated_at)
         VALUES ('2026-09-25', 'genai-infra', '', 'Skoðaði stillingar.', 'manual', '2026-09-25T09:05:00Z')",
        [],
    )
    .unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM billing_line_texts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}

#[test]
fn summarize_counts_are_zero_on_fresh_db() {
    let conn = open_memory().unwrap();
    let s = summarize(&conn).unwrap();
    assert_eq!(s.schema_version, SCHEMA_VERSION);
    assert_eq!(s.events, 0);
    assert_eq!(s.blocks, 0);
    assert_eq!(s.sessions, 0);
    assert_eq!(s.jira_tickets, 0);
}

#[test]
fn migrate_adds_ticket_origin_to_legacy_blocks_table_and_keeps_existing_rows_null() {
    // Spec 011 T001: pre-v17 blocks have no ticket_origin; the column is added
    // and existing rows stay NULL (read as Auto).
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            jira_issue TEXT,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL,
            description TEXT,
            estimated_by TEXT,
            flagged INTEGER NOT NULL DEFAULT 0,
            tempo_worklog_id TEXT,
            is_personal INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 0,
            exported_at TEXT,
            ignored_at TEXT,
            described_seconds INTEGER,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO blocks (day, jira_issue, started_at, ended_at, duration_seconds)
         VALUES ('2026-09-30', 'APRO-1', '2026-09-30T09:00:00Z', '2026-09-30T10:00:00Z', 3600)",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 16).unwrap();

    migrate(&conn).unwrap();

    let origin: Option<String> = conn
        .query_row("SELECT ticket_origin FROM blocks LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(origin, None);
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn schema_version_is_17_and_blocks_reject_a_ticket_origin_outside_the_check_constraint() {
    let conn = open_memory().unwrap();
    assert!(current_version(&conn).unwrap() >= 17);
    let insert = |origin: &str| {
        conn.execute(
            "INSERT INTO blocks (day, started_at, ended_at, duration_seconds, ticket_origin)
             VALUES ('2026-09-30', '2026-09-30T09:00:00Z', '2026-09-30T10:00:00Z', 3600, ?1)",
            [origin],
        )
    };
    for origin in ["event", "auto", "manual"] {
        insert(origin).unwrap();
    }
    insert("guessed")
        .expect_err("ticket_origin outside ('event','auto','manual') must be rejected");
}

#[test]
fn tempo_line_texts_enforces_origin_and_half_hour_override_and_keys_by_day_and_issue() {
    let conn = open_memory().unwrap();
    let insert = |issue: &str, origin: Option<&str>, override_seconds: Option<i64>| {
        conn.execute(
            "INSERT INTO tempo_line_texts
                (day, jira_issue, text, text_origin, source_hash, hours_override_seconds, updated_at)
             VALUES ('2026-09-30', ?1, NULL, ?2, NULL, ?3, '2026-09-30T09:00:00Z')",
            rusqlite::params![issue, origin, override_seconds],
        )
    };
    insert("APRO-1", Some("generated"), Some(5400)).unwrap();
    insert("APRO-2", Some("manual"), None).unwrap();
    insert("APRO-3", None, None).unwrap();
    insert("APRO-1", None, None).expect_err("(day, jira_issue) is the primary key");
    insert("APRO-4", Some("guessed"), None).expect_err("text_origin outside the check list");
    insert("APRO-5", None, Some(0)).expect_err("override must be positive");
    insert("APRO-6", None, Some(-1800)).expect_err("override must be positive");
    insert("APRO-7", None, Some(28_260)).expect("half-hour rule lives in code, not the table");
}

#[test]
fn migrate_v22_keeps_tempo_line_rows() {
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE tempo_line_texts (
            day TEXT NOT NULL,
            jira_issue TEXT NOT NULL,
            text TEXT,
            text_origin TEXT CHECK(text_origin IN ('generated', 'manual')),
            source_hash TEXT,
            hours_override_seconds INTEGER CHECK(hours_override_seconds IS NULL OR (hours_override_seconds > 0 AND hours_override_seconds % 1800 = 0)),
            updated_at TEXT NOT NULL,
            PRIMARY KEY(day, jira_issue)
        );
        INSERT INTO tempo_line_texts VALUES ('2026-11-02', 'APRO-1', 'Unnið í máli', 'generated', 'h1', 3600, '2026-11-02T09:00:00Z');
        INSERT INTO tempo_line_texts VALUES ('2026-11-02', 'APRO-2', 'Orlof', 'manual', NULL, NULL, '2026-11-02T10:00:00Z');",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 21).unwrap();
    migrate(&conn).unwrap();
    // (jira_issue, text, text_origin, source_hash, hours_override_seconds, updated_at)
    type LineRow = (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
        String,
    );
    let rows: Vec<LineRow> = conn
        .prepare(
            "SELECT jira_issue, text, text_origin, source_hash, hours_override_seconds, updated_at
             FROM tempo_line_texts ORDER BY jira_issue",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "APRO-1".into(),
                Some("Unnið í máli".into()),
                Some("generated".into()),
                Some("h1".into()),
                Some(3600),
                "2026-11-02T09:00:00Z".into()
            ),
            (
                "APRO-2".into(),
                Some("Orlof".into()),
                Some("manual".into()),
                None,
                None,
                "2026-11-02T10:00:00Z".into()
            ),
        ]
    );
    let pin = |issue: &str, secs: i64| {
        conn.execute(
            "INSERT INTO tempo_line_texts (day, jira_issue, hours_override_seconds, updated_at)
             VALUES ('2026-11-03', ?1, ?2, '2026-11-03T09:00:00Z')",
            rusqlite::params![issue, secs],
        )
    };
    pin("APRO-10", 28_260).expect("table no longer refuses a 7,85 h pin");
    pin("APRO-11", 0).expect_err("table still refuses zero");
    let body = crate::tempo_line_contract::SetTempoLineHours {
        day: "2026-11-03".into(),
        jira_issue: "APRO-1".into(),
        seconds: Some(2700),
    };
    crate::tempo_lines::pin_hours(&conn, &body)
        .expect_err("code still refuses 2700 on a work ticket");
    migrate(&conn).unwrap();
    assert_eq!(current_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn schema_v18_adds_status_category_and_tempo_readback_tables() {
    assert_eq!(SCHEMA_VERSION, 22);
    let conn = open_memory().unwrap();
    conn.execute(
        "INSERT INTO jira_tickets (key, summary) VALUES ('APRO-1', 's')",
        [],
    )
    .unwrap();
    let category: Option<String> = conn
        .query_row(
            "SELECT status_category FROM jira_tickets WHERE key='APRO-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(category, None, "NULL means unknown");

    let insert = |id: &str, owner: &str| {
        conn.execute(
            "INSERT INTO tempo_remote_worklogs
                (tempo_worklog_id, day, issue_id, jira_issue, seconds, description, owner, pulled_at)
             VALUES (?1, '2026-09-30', 10001, 'APRO-1', 1800, '', ?2, '2026-09-30T09:00:00Z')",
            rusqlite::params![id, owner],
        )
    };
    insert("1", "worklog").unwrap();
    insert("2", "outside").unwrap();
    insert("1", "worklog").expect_err("tempo_worklog_id is the primary key");
    insert("3", "tempo").expect_err("owner outside ('worklog','outside')");

    let required = |day: &str, seconds: i64| {
        conn.execute(
            "INSERT INTO tempo_required_days (day, required_seconds, pulled_at)
             VALUES (?1, ?2, '2026-09-30T09:00:00Z')",
            rusqlite::params![day, seconds],
        )
    };
    required("2026-09-30", 28800).unwrap();
    required("2026-10-01", 0).unwrap();
    required("2026-09-30", 28800).expect_err("day is the primary key");
    required("2026-10-02", -1).expect_err("required_seconds must be >= 0");
}

#[test]
fn migrate_from_v17_adds_status_category_to_existing_jira_tickets() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE jira_tickets (key TEXT PRIMARY KEY, summary TEXT NOT NULL, status TEXT,
            project_key TEXT, updated TEXT, issue_id TEXT,
            external INTEGER NOT NULL DEFAULT 0,
            fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')));
         INSERT INTO jira_tickets (key, summary) VALUES ('APRO-9', 'old');",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 17).unwrap();
    migrate(&conn).unwrap();
    let category: Option<String> = conn
        .query_row(
            "SELECT status_category FROM jira_tickets WHERE key='APRO-9'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(category, None);
    assert_eq!(current_version(&conn).unwrap(), 22);
    assert_eq!(
        detail_columns(&conn),
        DETAIL_COLUMNS,
        "v18 table gains the detail columns"
    );
}

const DETAIL_COLUMNS: [&str; 5] = [
    "issue_type",
    "priority",
    "due_date",
    "labels",
    "parent_summary",
];

fn detail_columns(conn: &Connection) -> Vec<String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(jira_tickets)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    DETAIL_COLUMNS
        .iter()
        .filter(|n| cols.iter().any(|c| c == *n))
        .map(|n| n.to_string())
        .collect()
}

#[test]
fn schema_v19_fresh_db_has_jira_ticket_detail_columns() {
    assert_eq!(detail_columns(&open_memory().unwrap()), DETAIL_COLUMNS);
}

#[test]
fn account_clue_tables_exist_and_schema_version_is_20() {
    let conn = open_memory().unwrap();
    assert_eq!(SCHEMA_VERSION, 22);
    assert_eq!(current_version(&conn).unwrap(), 22);
    conn.execute(
        "INSERT INTO account_clues (account_id, account_name, clue, hits, wrong)
         VALUES ('a1', 'Acme', 'invoice', 2, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO account_clues (account_id, account_name, clue, hits, wrong)
         VALUES ('a1', 'Acme', 'invoice', 0, 0)",
        [],
    )
    .expect_err("(account_id, clue) is the primary key");
    conn.execute(
        "INSERT INTO account_decisions (decided_at, summary, picked_id, guessed_id, correct, clues)
         VALUES ('2026-10-04T09:00:00Z', 'Fix invoice', 'a1', 'a2', 0, '[\"invoice\"]')",
        [],
    )
    .unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM account_decisions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(id, 1);
    conn.execute(
        "INSERT INTO account_ticket_counts (account_id, account_name, tickets) VALUES ('a1', 'Acme', 7)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO account_ticket_counts (account_id, account_name, tickets) VALUES ('a1', 'Acme', 8)",
        [],
    )
    .expect_err("account_id is the primary key");
}

#[test]
fn tempo_day_dismissals_table_is_keyed_by_day_without_a_version_bump() {
    let conn = open_memory().unwrap();
    conn.execute(
        "INSERT INTO tempo_day_dismissals (day, reason, dismissed_at)
         VALUES ('2026-10-02', 'sick day', '2026-10-03T08:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tempo_day_dismissals (day, reason, dismissed_at)
         VALUES ('2026-10-02', 'again', '2026-10-03T09:00:00Z')",
        [],
    )
    .expect_err("day is the primary key");
    assert_eq!(SCHEMA_VERSION, 22);
    assert_eq!(current_version(&conn).unwrap(), 22);
}

#[test]
fn migrate_adds_note_columns_to_legacy_blocks_table_and_keeps_existing_rows_null() {
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day TEXT NOT NULL,
            jira_issue TEXT,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL,
            description TEXT,
            estimated_by TEXT,
            flagged INTEGER NOT NULL DEFAULT 0,
            tempo_worklog_id TEXT,
            is_personal INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 0,
            exported_at TEXT,
            ignored_at TEXT,
            described_seconds INTEGER,
            ticket_origin TEXT,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );
        INSERT INTO blocks (day, started_at, ended_at, duration_seconds)
        VALUES ('2026-10-08', '2026-10-08T09:00:00Z', '2026-10-08T10:00:00Z', 3600);",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 20).unwrap();

    migrate(&conn).unwrap();
    migrate(&conn).unwrap();

    let block = crate::repo::get_block(&conn, 1).unwrap().unwrap();
    assert_eq!(block.rough_note, None);
    assert_eq!(block.description_origin, None);
}

#[test]
fn note_columns_round_trip_and_origin_check_rejects_unknown_value() {
    use crate::note_block_contract::DescriptionOrigin;
    let conn = open_memory().unwrap();
    for origin in ["note", "ai", "hand"] {
        conn.execute(
            "INSERT INTO blocks (day, started_at, ended_at, duration_seconds, rough_note, description_origin)
             VALUES ('2026-10-08', '2026-10-08T09:00:00Z', '2026-10-08T10:00:00Z', 3600, 'fixed login', ?1)",
            [origin],
        )
        .unwrap();
    }
    let blocks = crate::repo::list_blocks_for_day(&conn, "2026-10-08").unwrap();
    let origins: Vec<_> = blocks.iter().map(|b| b.description_origin).collect();
    assert_eq!(
        origins,
        vec![
            Some(DescriptionOrigin::Note),
            Some(DescriptionOrigin::Ai),
            Some(DescriptionOrigin::Hand)
        ]
    );
    assert_eq!(blocks[0].rough_note.as_deref(), Some("fixed login"));
    let by_id = crate::repo::get_block(&conn, blocks[1].id)
        .unwrap()
        .unwrap();
    assert_eq!(by_id.description_origin, Some(DescriptionOrigin::Ai));
    assert_eq!(by_id.rough_note.as_deref(), Some("fixed login"));

    conn.execute(
        "INSERT INTO blocks (day, started_at, ended_at, duration_seconds, description_origin)
         VALUES ('2026-10-08', '2026-10-08T09:00:00Z', '2026-10-08T10:00:00Z', 3600, 'robot')",
        [],
    )
    .expect_err("description_origin outside ('note','ai','hand') must be rejected");
}
