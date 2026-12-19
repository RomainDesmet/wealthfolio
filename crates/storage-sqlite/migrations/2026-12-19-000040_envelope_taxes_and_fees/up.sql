-- « Fiscalité et frais » : the tax rules of each envelope, the funds' ongoing
-- charges entered by the user, and the settings of the Enveloppes tab.

-- Ongoing charges (frais courants) of a fund, percent per year, entered on
-- the asset page; without a row, the provider's expense ratio applies. No
-- foreign key, like the envelopes: kept on this device, not synced.
CREATE TABLE asset_ongoing_charges (
    asset_id TEXT PRIMARY KEY NOT NULL,
    ongoing_charges_pct TEXT NOT NULL,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- HOUSEHOLD: SINGLE or COUPLE (one assurance-vie allowance per household).
-- ASSUMED_RETURN_PCT: gross yearly return of the fee projection.
CREATE TABLE envelope_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- The 2026 tax figures, checked in December 2026 on the official pages
-- given with each rule. Rates in percent, amounts in euros. Prélèvements
-- sociaux: 18,6 % since the LFSS 2026 (CSG 10,6 %), except assurance-vie,
-- PEL and CEL, which stay at 17,2 % (F2329, « Revenus de 2026 »). A PER
-- takes no rule: taxed at exit, by choices.
INSERT INTO envelope_rules (envelope_type, kind, value, effective_from, source_url) VALUES
    ('PEA', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22449'),
    ('PEA', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('PEA', 'INCOME_TAX_AFTER_MILESTONE_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22449'),
    ('PEA_PME', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22449'),
    ('PEA_PME', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('PEA_PME', 'INCOME_TAX_AFTER_MILESTONE_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22449'),
    ('ASSURANCE_VIE', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22414'),
    ('ASSURANCE_VIE', 'SOCIAL_CHARGES_PCT', '17.2', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('ASSURANCE_VIE', 'INCOME_TAX_AFTER_MILESTONE_PCT', '7.5', '2026-01-01', 'https://www.impots.gouv.fr/particulier/lassurance-vie-et-le-pea-0'),
    ('ASSURANCE_VIE', 'YEARLY_ALLOWANCE_SINGLE', '4600', '2026-01-01', 'https://www.impots.gouv.fr/particulier/lassurance-vie-et-le-pea-0'),
    ('ASSURANCE_VIE', 'YEARLY_ALLOWANCE_COUPLE', '9200', '2026-01-01', 'https://www.impots.gouv.fr/particulier/lassurance-vie-et-le-pea-0'),
    ('ASSURANCE_VIE', 'REDUCED_RATE_PREMIUMS_CEILING', '150000', '2026-01-01', 'https://www.impots.gouv.fr/particulier/lassurance-vie-et-le-pea-0'),
    ('CTO', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F21618'),
    ('CTO', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('LIVRET_A', 'INCOME_TAX_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LIVRET_A', 'SOCIAL_CHARGES_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LDDS', 'INCOME_TAX_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LDDS', 'SOCIAL_CHARGES_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LEP', 'INCOME_TAX_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LEP', 'SOCIAL_CHARGES_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LIVRET_JEUNE', 'INCOME_TAX_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('LIVRET_JEUNE', 'SOCIAL_CHARGES_PCT', '0', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('CEL', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F16136'),
    ('CEL', 'SOCIAL_CHARGES_PCT', '17.2', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('PEL', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F16140'),
    ('PEL', 'SOCIAL_CHARGES_PCT', '17.2', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('COMPTE_A_TERME', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2613'),
    ('COMPTE_A_TERME', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('CRYPTO_WALLET', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.impots.gouv.fr/particulier/les-cessions-mobilieres'),
    ('CRYPTO_WALLET', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('CRYPTO_WALLET', 'YEARLY_SALES_EXEMPTION', '305', '2026-01-01', 'https://www.impots.gouv.fr/sites/default/files/formulaires/2086/2026/2086_5515.pdf'),
    ('CRYPTO_PLATFORM', 'INCOME_TAX_PCT', '12.8', '2026-01-01', 'https://www.impots.gouv.fr/particulier/les-cessions-mobilieres'),
    ('CRYPTO_PLATFORM', 'SOCIAL_CHARGES_PCT', '18.6', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2329'),
    ('CRYPTO_PLATFORM', 'YEARLY_SALES_EXEMPTION', '305', '2026-01-01', 'https://www.impots.gouv.fr/sites/default/files/formulaires/2086/2026/2086_5515.pdf');
