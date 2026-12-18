-- Livelier default colours for the built-in spending categories and their
-- subcategories, which share their parent's colour. A category whose colour
-- someone changed keeps it: only rows still on the old default move.
WITH palette (category_id, old_color, new_color) AS (
  VALUES
    ('cat_housing', '#a35742', '#DB8265'),
    ('cat_groceries', '#355c4c', '#64A067'),
    ('cat_food', '#b89a4c', '#D1AB39'),
    ('cat_transport', '#7b96c9', '#55AAD0'),
    ('cat_shopping', '#8e7cb3', '#A167AB'),
    ('cat_entertainment', '#b0552e', '#D56D4D'),
    ('cat_health', '#6b8e54', '#47ABB8'),
    ('cat_bills', '#4f6b92', '#747DB0'),
    ('cat_personal', '#b74583', '#D47C9A'),
    ('cat_education', '#24837b', '#5EA19A'),
    ('cat_travel', '#3171b2', '#4C93CC'),
    ('cat_gifts', '#af3029', '#C44A73'),
    ('cat_fees', '#9c998e', '#A0ABB0'),
    ('cat_other_expense', '#b6b2a4', '#A79A95')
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
