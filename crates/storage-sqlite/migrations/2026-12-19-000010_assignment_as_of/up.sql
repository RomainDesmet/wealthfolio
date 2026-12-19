-- Date a weighted classification describes (e.g. the "as of" date of an issuer's fund
-- composition). Empty for classifications that carry no date (hand-entered, provider profile).
ALTER TABLE asset_taxonomy_assignments ADD COLUMN as_of TEXT;
