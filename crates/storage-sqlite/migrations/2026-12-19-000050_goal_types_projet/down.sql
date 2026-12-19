-- Back to the car and wedding types for the projects that carry their picture.
UPDATE goals
SET goal_type = cover_image_key,
    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
WHERE goal_type = 'project'
  AND cover_image_key IN ('car', 'wedding');
