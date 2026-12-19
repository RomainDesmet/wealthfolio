-- The French goal types: a car and a wedding become one « Projet » goal (a trip, a car,
-- a wedding…). The cover image keeps the picture each goal had, and updated_at moves so
-- sync carries the change.
-- What the down migration needs to undo exactly this, and nothing else.
CREATE TABLE goal_types_projet_undo AS
SELECT id, goal_type, cover_image_key
FROM goals
WHERE goal_type IN ('car', 'wedding');

UPDATE goals
SET cover_image_key = COALESCE(cover_image_key, goal_type),
    goal_type = 'project',
    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
WHERE goal_type IN ('car', 'wedding');
