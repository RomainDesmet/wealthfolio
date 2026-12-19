-- Projects that were a car or a wedding go back to their type, read from their cover image.
UPDATE goals
SET goal_type = cover_image_key
WHERE goal_type = 'project'
  AND cover_image_key IN ('car', 'wedding');
