-- Back to the earlier defaults, for rows still on the brighter ones.
WITH palette (category_id, old_color, new_color) AS (
  VALUES
    ('cat_housing', '#db8265', '#A35742'),
    ('cat_groceries', '#64a067', '#355c4c'),
    ('cat_food', '#d1ab39', '#B89A4C'),
    ('cat_transport', '#55aad0', '#7B96C9'),
    ('cat_shopping', '#a167ab', '#8E7CB3'),
    ('cat_entertainment', '#d56d4d', '#B0552E'),
    ('cat_health', '#47abb8', '#6B8E54'),
    ('cat_bills', '#747db0', '#4F6B92'),
    ('cat_personal', '#d47c9a', '#B74583'),
    ('cat_education', '#5ea19a', '#24837B'),
    ('cat_travel', '#4c93cc', '#3171B2'),
    ('cat_gifts', '#c44a73', '#AF3029'),
    ('cat_fees', '#a0abb0', '#9C998E'),
    ('cat_other_expense', '#a79a95', '#B6B2A4')
)
UPDATE taxonomy_categories
SET color = (
  SELECT new_color FROM palette
  WHERE palette.category_id = COALESCE(taxonomy_categories.parent_id, taxonomy_categories.id)
)
WHERE taxonomy_id = 'spending_categories'
  AND EXISTS (
    SELECT 1 FROM palette
    WHERE palette.category_id = COALESCE(taxonomy_categories.parent_id, taxonomy_categories.id)
      AND lower(taxonomy_categories.color) = palette.old_color
  );
