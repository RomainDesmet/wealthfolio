-- The French goal types: a car and a wedding become one « Projet » goal (a trip, a car,
-- a wedding…). The cover image keeps the picture each goal had.
UPDATE goals
SET cover_image_key = COALESCE(cover_image_key, goal_type),
    goal_type = 'project'
WHERE goal_type IN ('car', 'wedding');
