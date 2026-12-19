/** One line of a refund link — mirrors `wealthfolio_spending::refund_links::RefundLinkLine`. */
export interface RefundLinkLine {
  id: string;
  accountId: string;
  activityDate: string;
  /** The bank's text: the description, else the note. */
  label?: string | null;
  /** Absolute amount, in `currency`. */
  amount: number;
  currency: string;
}

/** A purchase a refund pays back, with the part of the refund it gets. */
export interface RefundLinkOriginal extends RefundLinkLine {
  refunded: number;
}

/** A linked refund and the purchases it pays back that still exist. */
export interface RefundLink {
  refund: RefundLinkLine;
  originals: RefundLinkOriginal[];
}

/** A purchase the refund could be linked to, best match first. */
export interface RefundLinkCandidate extends RefundLinkLine {
  /** What other refunds already pay back of this purchase. */
  refundedElsewhere: number;
  /** Already one of this refund's purchases. */
  linked: boolean;
  /** The purchase's spending category, when it has a single one. */
  categoryId?: string | null;
  /** Spending categories its split lines use (0 without splits). */
  splitCount: number;
}

export interface RefundLinkCandidatesRequest {
  refundId: string;
  search?: string;
  limit?: number;
}
