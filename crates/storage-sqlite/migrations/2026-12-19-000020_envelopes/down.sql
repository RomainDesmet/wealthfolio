DROP TABLE IF EXISTS envelope_rules;
DROP TABLE IF EXISTS account_envelopes;

CREATE TABLE contribution_limits (
    id TEXT PRIMARY KEY NOT NULL,
    group_name TEXT NOT NULL,
    contribution_year INTEGER NOT NULL,
    limit_amount NUMERIC NOT NULL,
    account_ids TEXT,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    start_date TIMESTAMP NULL,
    end_date TIMESTAMP NULL,
    is_recurring BOOLEAN NOT NULL DEFAULT 0,
    excluded_activity_ids TEXT
);

INSERT INTO sync_table_state (table_name, enabled) VALUES ('contribution_limits', 1);
