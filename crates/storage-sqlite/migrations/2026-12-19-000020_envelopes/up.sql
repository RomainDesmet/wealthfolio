-- Enveloppes : the French envelope of each account (PEA, assurance-vie,
-- livrets...), its fees, and the dated rules its ceilings come from. They
-- replace the generic contribution limits, which are dropped: a limit (a
-- yearly amount over a list of accounts) has no envelope type, opening date
-- or fee to carry over, so no row converts.

-- No foreign key: like the other per-account settings, the row goes when the
-- account is deleted (account cleanup), and survives a sync snapshot that
-- replaces the accounts table.
CREATE TABLE account_envelopes (
    account_id TEXT PRIMARY KEY NOT NULL,
    envelope_type TEXT NOT NULL,
    -- Dates are calendar days, YYYY-MM-DD.
    opening_date TEXT,
    -- Assurance-vie: date of the first versement when it differs.
    first_deposit_date TEXT,
    -- Titulaire: per-person ceilings (PEA with PEA-PME) are shared by holder.
    holder TEXT,
    -- Rates in percent (0.6 = 0.6 %), amounts in the account's currency.
    management_fee_pct TEXT,
    deposit_fee_pct TEXT,
    custody_fee_pct TEXT,
    custody_fee_amount TEXT,
    arbitration_fee_pct TEXT,
    arbitration_fee_amount TEXT,
    -- Versements made before the history the app holds, in euros, as of a day.
    deposits_baseline_amount TEXT,
    deposits_baseline_as_of TEXT,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- One row per envelope type, rule kind and effective date: a yearly change
-- is a new date, not a code change. Values are euros (ceilings) or years.
CREATE TABLE envelope_rules (
    envelope_type TEXT NOT NULL,
    kind TEXT NOT NULL,
    value TEXT NOT NULL,
    effective_from TEXT NOT NULL,
    source_url TEXT,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (envelope_type, kind, effective_from)
);

-- Figures checked on service-public.gouv.fr in December 2026.
INSERT INTO envelope_rules (envelope_type, kind, value, effective_from, source_url) VALUES
    ('PEA', 'DEPOSIT_CEILING', '150000', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2385'),
    ('PEA', 'MILESTONE_YEARS', '5', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2385'),
    ('PEA_PME', 'COMBINED_DEPOSIT_CEILING', '225000', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2385'),
    ('PEA_PME', 'MILESTONE_YEARS', '5', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2385'),
    ('ASSURANCE_VIE', 'MILESTONE_YEARS', '8', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F22414'),
    ('LIVRET_A', 'BALANCE_CEILING', '22950', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2365'),
    ('LDDS', 'BALANCE_CEILING', '12000', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2368'),
    ('LEP', 'BALANCE_CEILING', '10000', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2367'),
    ('LIVRET_JEUNE', 'BALANCE_CEILING', '1600', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2904'),
    ('CEL', 'BALANCE_CEILING', '15300', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F16136'),
    ('PEL', 'DEPOSIT_CEILING', '61200', '2026-01-01', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F16140');

-- The generic contribution limits and their sync bookkeeping.
DROP TABLE IF EXISTS contribution_limits;
DELETE FROM sync_outbox WHERE entity IN ('contribution_limit', 'contribution_limit_v2');
DELETE FROM sync_entity_metadata WHERE entity IN ('contribution_limit', 'contribution_limit_v2');
DELETE FROM sync_applied_events WHERE entity IN ('contribution_limit', 'contribution_limit_v2');
DELETE FROM sync_table_state WHERE table_name = 'contribution_limits';
