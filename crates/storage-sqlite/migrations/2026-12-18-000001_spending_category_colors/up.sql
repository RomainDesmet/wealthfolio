-- Brighter default colours for the built-in spending categories and their
-- subcategories, which share their parent's colour. A category whose colour
-- someone changed keeps it: only rows still on the old default move.
WITH palette (category_id, old_color, new_color) AS (
  VALUES
    ('cat_housing', '#a35742', '#FF8A65'),
    ('cat_groceries', '#355c4c', '#66BB6A'),
    ('cat_food', '#b89a4c', '#FFCA28'),
    ('cat_transport', '#7b96c9', '#4FC3F7'),
    ('cat_shopping', '#8e7cb3', '#BA68C8'),
    ('cat_entertainment', '#b0552e', '#FF7043'),
    ('cat_health', '#6b8e54', '#26C6DA'),
    ('cat_bills', '#4f6b92', '#7986CB'),
    ('cat_personal', '#b74583', '#F48FB1'),
    ('cat_education', '#24837b', '#4DB6AC'),
    ('cat_travel', '#3171b2', '#42A5F5'),
    ('cat_gifts', '#af3029', '#EC407A'),
    ('cat_fees', '#9c998e', '#B0BEC5'),
    ('cat_other_expense', '#b6b2a4', '#BCAAA4')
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
