import i18n from "i18next";
import { useMemo } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { QueryKeys } from "@/lib/query-keys";

import {
  getRefundLinkCandidates,
  getRefundLinks,
  linkRefund,
  unlinkRefund,
} from "../adapters/refund-links";
import { invalidateSpendingCaches } from "../lib/invalidation";
import { buildRefundLinkIndex, type RefundLinkIndex } from "../lib/refund-links";
import type { RefundLink, RefundLinkCandidate } from "../types/refund-link";

/** Under the transactions key, so every spending invalidation refreshes it. */
export const REFUND_LINKS_QUERY_KEY = [QueryKeys.SPENDING_TRANSACTIONS, "refund-links"] as const;

const NO_LINKS: RefundLink[] = [];

/** Every linked refund on the Spending accounts, indexed both ways. */
export function useRefundLinks(): RefundLinkIndex {
  const { data = NO_LINKS } = useQuery<RefundLink[], Error>({
    queryKey: REFUND_LINKS_QUERY_KEY,
    queryFn: getRefundLinks,
  });
  return useMemo(() => buildRefundLinkIndex(data), [data]);
}

export function useRefundLinkCandidates(refundId: string | null, search: string) {
  return useQuery<RefundLinkCandidate[], Error>({
    queryKey: [...REFUND_LINKS_QUERY_KEY, "candidates", refundId, search],
    queryFn: () =>
      getRefundLinkCandidates({ refundId: refundId!, search: search || undefined, limit: 60 }),
    enabled: !!refundId,
    placeholderData: (previous) => previous,
  });
}

export function useLinkRefund() {
  const queryClient = useQueryClient();
  return useMutation<void, Error, { refundId: string; originalIds: string[] }>({
    mutationFn: ({ refundId, originalIds }) => linkRefund(refundId, originalIds),
    onSuccess: () => {
      invalidateSpendingCaches(queryClient);
      toast.success(i18n.t("spending:refundLinks.linked"));
    },
    onError: () => toast.error(i18n.t("spending:refundLinks.linkFailed")),
  });
}

export function useUnlinkRefund() {
  const queryClient = useQueryClient();
  return useMutation<void, Error, { refundId: string }>({
    mutationFn: ({ refundId }) => unlinkRefund(refundId),
    onSuccess: () => {
      invalidateSpendingCaches(queryClient);
      toast.success(i18n.t("spending:refundLinks.unlinked"));
    },
    onError: () => toast.error(i18n.t("spending:refundLinks.unlinkFailed")),
  });
}
