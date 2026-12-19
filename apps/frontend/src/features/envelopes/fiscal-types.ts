// « Fiscalité et frais » — mirrors crates/core/src/envelopes/envelopes_fiscal.rs,
// envelopes_tax.rs and envelopes_fees.rs. Amounts in euros unless said.
import type { EnvelopeAccountSummary, EnvelopeType, Seniority } from "@/lib/types";

export type Household = "SINGLE" | "COUPLE";

export interface FiscalSettings {
  household: Household;
  /** Gross yearly return of the fee projection, in percent. */
  assumedReturnPct: number;
}

export type TaxRegime =
  | "GAIN_ON_WITHDRAWAL"
  | "UNREALIZED_GAINS"
  | "TAXED_EACH_YEAR"
  | "AT_EXIT_NOT_COMPUTED"
  | "NOT_APPLICABLE";

export type TaxNote =
  | "SENIORITY_UNKNOWN"
  | "CLOSURE_BEFORE_MILESTONE"
  | "ALLOWANCE_SHARED"
  | "PREMIUMS_ABOVE_REDUCED_CEILING"
  | "FONDS_EUROS_CHARGED_YEARLY"
  | "BASIS_UNKNOWN"
  | "TAXED_EACH_YEAR"
  | "EXEMPT"
  | "AT_EXIT_NOT_COMPUTED"
  | "WITHIN_SALES_EXEMPTION"
  | "GLOBAL_PORTFOLIO_GAIN"
  | "ONLY_UNREALIZED_LEFT"
  | "NO_GAIN"
  | "RULES_MISSING"
  | "HOLDER_UNKNOWN"
  | "LOSSES_OFFSET";

export interface MilestoneChange {
  years: number;
  date: string;
  inYears: number;
  inMonths: number;
  /** The household's latent tax would fall by this much. */
  decrease: number;
  taxAfter: number;
}

export interface LatentTax {
  regime: TaxRegime;
  gain: number | null;
  incomeTax: number;
  socialCharges: number;
  total: number;
  incomeTaxPct?: number;
  socialChargesPct?: number;
  allowanceUsed?: number;
  reducedRateShare?: number;
  milestoneReached?: boolean;
  nextMilestone?: MilestoneChange;
  notes?: TaxNote[];
  rulesEffectiveFrom?: string;
  sourceUrls?: string[];
}

export type ChargesSource = "USER" | "PROVIDER";

export interface FundPosition {
  assetId: string;
  name: string | null;
  symbol: string | null;
  value: number;
  ongoingChargesPct: number | null;
  source?: ChargesSource;
}

export interface FeeProjection {
  years: number;
  withoutFees: number;
  withFees: number;
  cost: number;
}

export type FeeNote =
  | "CHARGES_UNKNOWN_FOR_SOME"
  | "NO_ENVELOPE_FEES"
  | "DEPOSIT_FEES_NOT_PROJECTED"
  | "ARBITRATION_NOT_COUNTED";

export interface FeeEstimate {
  yearlyTotal: number;
  fundCharges: number;
  management: number;
  custody: number;
  depositFeesLastYear?: number;
  effectiveRatePct?: number;
  positionsKnownValue: number;
  positionsUnknownValue: number;
  positionsUnknownCount: number;
  projections: FeeProjection[];
  notes?: FeeNote[];
}

export type FiscalNote =
  | "NO_VALUATION"
  | "CONVERSION_MISSING"
  | "HOLDINGS_TRACKED"
  | "POSITIONS_UNAVAILABLE"
  | "BASIS_UNCERTAIN"
  | "BASIS_PARTLY_UNKNOWN"
  | "CONVERTED_AT_TODAYS_RATE";

export interface AccountFiscal {
  account: EnvelopeAccountSummary;
  envelopeType: EnvelopeType | null;
  holder?: string;
  seniority?: Seniority;
  valuedOn?: string;
  value: number | null;
  netContribution: number | null;
  tax?: LatentTax;
  netAfterTax: number | null;
  fees?: FeeEstimate;
  notes?: FiscalNote[];
}

export interface FeeLine extends FundPosition {
  accountId: string;
  accountName: string;
  yearlyCost: number | null;
}

export interface FiscalTotals {
  value: number;
  latentTax: number;
  netAfterTax: number;
  yearlyFees: number;
  projections: FeeProjection[];
  unknownChargesCount: number;
  unknownChargesValue: number;
}

export interface FiscalOverview {
  today: string;
  currency: string;
  settings: FiscalSettings;
  accounts: AccountFiscal[];
  totals: FiscalTotals;
  feeLines: FeeLine[];
  baseCurrency: string;
  latentTaxBase: number | null;
}

export interface AssetOngoingCharges {
  assetId: string;
  userPct: number | null;
  providerPct: number | null;
  effectivePct: number | null;
  source: ChargesSource | null;
}

/** What a read of the provider's ongoing charges found. */
export interface ProviderChargesRead {
  read: number;
  notFound: number;
  failed: number;
  /** Funds left for a later read, the time budget being spent. */
  left: number;
}
