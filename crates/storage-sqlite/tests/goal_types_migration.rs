//! The French goal types migration: car and wedding goals become projects, keep their
//! picture and move their updated_at, and nothing else is left in the database; the down
//! migration turns the projects carrying a car or wedding picture back.
#![allow(clippy::unwrap_used, reason = "test code")]

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::Text;

const UP: &str = include_str!("../migrations/2026-12-19-000050_goal_types_projet/up.sql");
const DOWN: &str = include_str!("../migrations/2026-12-19-000050_goal_types_projet/down.sql");
const BEFORE: &str = "2026-01-01T00:00:00Z";

#[derive(QueryableByName, Debug, PartialEq)]
struct Row {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    goal_type: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
    cover_image_key: Option<String>,
    #[diesel(sql_type = Text)]
    updated_at: String,
}

fn rows(conn: &mut SqliteConnection) -> Vec<Row> {
    diesel::sql_query("SELECT id, goal_type, cover_image_key, updated_at FROM goals ORDER BY id")
        .load(conn)
        .unwrap()
}

/// (id, goal_type, cover_image_key, updated_at moved)
fn summary(rows: &[Row]) -> Vec<(&str, &str, Option<&str>, bool)> {
    rows.iter()
        .map(|row| {
            (
                row.id.as_str(),
                row.goal_type.as_str(),
                row.cover_image_key.as_deref(),
                row.updated_at != BEFORE,
            )
        })
        .collect()
}

fn database() -> SqliteConnection {
    let mut conn = SqliteConnection::establish(":memory:").unwrap();
    conn.batch_execute(&format!(
        "CREATE TABLE goals (
            id TEXT PRIMARY KEY NOT NULL,
            goal_type TEXT NOT NULL,
            cover_image_key TEXT,
            updated_at TEXT NOT NULL
        );
        INSERT INTO goals (id, goal_type, cover_image_key, updated_at) VALUES
            ('a-car', 'car', 'car', '{BEFORE}'),
            ('b-wedding', 'wedding', NULL, '{BEFORE}'),
            ('c-custom', 'custom_save_up', 'custom_save_up', '{BEFORE}'),
            ('d-project', 'project', 'project', '{BEFORE}'),
            ('e-retirement', 'retirement', NULL, '{BEFORE}');"
    ))
    .unwrap();
    conn
}

#[test]
fn car_and_wedding_goals_become_projects_and_move_for_sync() {
    let mut conn = database();
    conn.batch_execute(UP).unwrap();
    assert_eq!(
        summary(&rows(&mut conn)),
        [
            ("a-car", "project", Some("car"), true),
            ("b-wedding", "project", Some("wedding"), true),
            ("c-custom", "custom_save_up", Some("custom_save_up"), false),
            ("d-project", "project", Some("project"), false),
            ("e-retirement", "retirement", None, false),
        ]
    );
}

#[test]
fn up_leaves_no_table_behind() {
    let mut conn = database();
    conn.batch_execute(UP).unwrap();
    let tables: i64 = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
        "(SELECT COUNT(*) FROM sqlite_master WHERE type = 'table')",
    ))
    .get_result(&mut conn)
    .unwrap();
    assert_eq!(tables, 1);
}

#[test]
fn down_turns_the_car_and_wedding_pictures_back_into_their_types() {
    let mut conn = database();
    conn.batch_execute(UP).unwrap();
    conn.batch_execute(DOWN).unwrap();
    assert_eq!(
        summary(&rows(&mut conn)),
        [
            ("a-car", "car", Some("car"), true),
            ("b-wedding", "wedding", Some("wedding"), true),
            ("c-custom", "custom_save_up", Some("custom_save_up"), false),
            // A project from before the migration stays a project.
            ("d-project", "project", Some("project"), false),
            ("e-retirement", "retirement", None, false),
        ]
    );
}
