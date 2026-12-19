import type { CashActivityType } from "@/features/spending/lib/constants";

import type { TreasuryFlows } from "../types";

/** Below this, an amount is a rounding residue and reads as nothing. */
const NEGLIGIBLE = 0.005;
/** From this amount (in the report currency) an unexplained change is worth a look. */
const NOTICEABLE_UNEXPLAINED = 1;

export const isNegligible = (amount: number) => Math.abs(amount) < NEGLIGIBLE;
export const isNoticeableUnexplained = (amount: number) =>
  Math.abs(amount) >= NOTICEABLE_UNEXPLAINED;

export type ReconciliationKey =
  | "income"
  | "spending"
  | "excludedSpending"
  | "saved"
  | "fromSavings"
  | "internalTransfers"
  | "other"
  | "pending"
  | "unexplained";

/** One line between the opening and the closing balance. */
export interface ReconciliationLine {
  key: ReconciliationKey;
  /** Signed effect on the balance: positive came in, negative went out. */
  amount: number;
  /**
   * The activity types that line lists in the transactions view; none lists
   * them all (the line mixes types, or is what the activities leave out).
   */
  types?: readonly CashActivityType[];
  /** The line is the excluded categories' spending: list those categories. */
  excludedCategories?: boolean;
}

// Income and Spending always show, as on the Spending tab; the other lines
// only when they moved the balance.
const ALWAYS_SHOWN: ReadonlySet<ReconciliationKey> = new Set(["income", "spending"]);

/** The lines that take the opening balance to the closing one, in reading order. */
export function reconciliationLines(flows: TreasuryFlows): ReconciliationLine[] {
  const lines: ReconciliationLine[] = [
    {
      key: "income",
      amount: flows.income,
      types: ["DEPOSIT", "INTEREST", "TRANSFER_IN", "CREDIT"],
    },
    {
      key: "spending",
      amount: -flows.spending,
      types: ["WITHDRAWAL", "FEE", "TAX", "TRANSFER_OUT", "CREDIT"],
    },
    { key: "excludedSpending", amount: -flows.excludedSpending, excludedCategories: true },
    { key: "saved", amount: -flows.saved, types: ["TRANSFER_OUT"] },
    { key: "fromSavings", amount: flows.fromSavings, types: ["TRANSFER_IN"] },
    {
      key: "internalTransfers",
      amount: flows.internalTransfers,
      types: ["TRANSFER_IN", "TRANSFER_OUT"],
    },
    { key: "other", amount: flows.other },
    { key: "pending", amount: flows.pending },
    { key: "unexplained", amount: flows.unexplained },
  ];
  return lines.filter((line) => ALWAYS_SHOWN.has(line.key) || !isNegligible(line.amount));
}

/**
 * A month's row in the table: the Spending figures in their own columns, and
 * the rest of what moved the balance gathered under Other. Signed effects on
 * the balance; the columns add up to the change.
 */
export function tableColumns(flows: TreasuryFlows) {
  return {
    income: flows.income,
    spending: -flows.spending,
    saving: flows.fromSavings - flows.saved,
    other: flows.internalTransfers + flows.other + flows.pending - flows.excludedSpending,
    unexplained: flows.unexplained,
  };
}

/** The months table row of a month ("YYYY-MM"), for the chart to scroll to. */
export const treasuryMonthRowId = (month: string) => `treasury-month-${month}`;
