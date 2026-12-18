import { invoke, logger } from "#platform";

import type {
  RefundLink,
  RefundLinkCandidate,
  RefundLinkCandidatesRequest,
} from "../types/refund-link";

export const getRefundLinks = async (): Promise<RefundLink[]> => {
  try {
    return await invoke<RefundLink[]>("get_refund_links");
  } catch (error) {
    logger.error("Error fetching refund links.");
    throw error;
  }
};

export const getRefundLinkCandidates = async (
  request: RefundLinkCandidatesRequest,
): Promise<RefundLinkCandidate[]> => {
  try {
    return await invoke<RefundLinkCandidate[]>("get_refund_link_candidates", { request });
  } catch (error) {
    logger.error("Error fetching purchases for a refund.");
    throw error;
  }
};

export const linkRefund = async (refundId: string, originalIds: string[]): Promise<void> => {
  try {
    await invoke<void>("link_refund", { refundId, originalIds });
  } catch (error) {
    logger.error("Error linking a refund.");
    throw error;
  }
};

export const unlinkRefund = async (refundId: string): Promise<void> => {
  try {
    await invoke<void>("unlink_refund", { refundId });
  } catch (error) {
    logger.error("Error unlinking a refund.");
    throw error;
  }
};
