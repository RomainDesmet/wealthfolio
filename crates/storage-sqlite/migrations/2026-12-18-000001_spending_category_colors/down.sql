-- Back to the earlier defaults, for rows still on the brighter ones.
WITH palette (category_id, old_color, new_color) AS (
  VALUES
    ('cat_housing', '#ff8a65', '#A35742'),
    ('cat_groceries', '#66bb6a', '#355c4c'),
    ('cat_food', '#ffca28', '#B89A4C'),
    ('cat_transport', '#4fc3f7', '#7B96C9'),
    ('cat_shopping', '#ba68c8', '#8E7CB3'),
    ('cat_entertainment', '#ff7043', '#B0552E'),
    ('cat_health', '#26c6da', '#6B8E54'),
    ('cat_bills', '#7986cb', '#4F6B92'),
    ('cat_personal', '#f48fb1', '#B74583'),
    ('cat_education', '#4db6ac', '#24837B'),
    ('cat_travel', '#42a5f5', '#3171B2'),
    ('cat_gifts', '#ec407a', '#AF3029'),
    ('cat_fees', '#b0bec5', '#9C998E'),
    ('cat_other_expense', '#bcaaa4', '#B6B2A4')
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
