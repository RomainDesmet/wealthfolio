-- Back to the car and wedding types, with the cover image each goal had before, for the
-- goals the up migration changed and that are still projects.
UPDATE goals
SET goal_type = (SELECT u.goal_type FROM goal_types_projet_undo u WHERE u.id = goals.id),
    cover_image_key = (
        SELECT u.cover_image_key FROM goal_types_projet_undo u WHERE u.id = goals.id
    ),
    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
WHERE goal_type = 'project'
  AND id IN (SELECT id FROM goal_types_projet_undo);

DROP TABLE goal_types_projet_undo;
