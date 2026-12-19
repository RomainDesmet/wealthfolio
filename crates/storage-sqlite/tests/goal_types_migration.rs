//! The French goal types migration: car and wedding goals become projects, and keep
//! their picture.
#![allow(clippy::unwrap_used, reason = "test code")]

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::Text;

#[derive(QueryableByName, Debug, PartialEq)]
struct Row {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    goal_type: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
    cover_image_key: Option<String>,
}

fn rows(conn: &mut SqliteConnection) -> Vec<Row> {
    diesel::sql_query("SELECT id, goal_type, cover_image_key FROM goals ORDER BY id")
        .load(conn)
        .unwrap()
}

fn row(id: &str, goal_type: &str, cover: Option<&str>) -> Row {
    Row {
        id: id.into(),
        goal_type: goal_type.into(),
        cover_image_key: cover.map(str::to_string),
    }
}

#[test]
fn car_and_wedding_goals_become_projects_and_back() {
    let mut conn = SqliteConnection::establish(":memory:").unwrap();
    conn.batch_execute(
        "CREATE TABLE goals (
            id TEXT PRIMARY KEY NOT NULL,
            goal_type TEXT NOT NULL,
            cover_image_key TEXT
        );
        INSERT INTO goals (id, goal_type, cover_image_key) VALUES
            ('a-car', 'car', 'car'),
            ('b-wedding', 'wedding', NULL),
            ('c-custom', 'custom_save_up', 'custom_save_up'),
            ('d-home', 'home', 'home'),
            ('e-retirement', 'retirement', NULL);",
    )
    .unwrap();

    conn.batch_execute(include_str!(
        "../migrations/2026-12-19-000050_goal_types_projet/up.sql"
    ))
    .unwrap();
    assert_eq!(
        rows(&mut conn),
        [
            row("a-car", "project", Some("car")),
            row("b-wedding", "project", Some("wedding")),
            row("c-custom", "custom_save_up", Some("custom_save_up")),
            row("d-home", "home", Some("home")),
            row("e-retirement", "retirement", None),
        ]
    );

    conn.batch_execute(include_str!(
        "../migrations/2026-12-19-000050_goal_types_projet/down.sql"
    ))
    .unwrap();
    assert_eq!(
        rows(&mut conn)[..2],
        [
            row("a-car", "car", Some("car")),
            row("b-wedding", "wedding", Some("wedding")),
        ]
    );
}
