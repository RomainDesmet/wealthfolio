import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  deleteAccountEnvelope,
  deleteEnvelopeRuleSet,
  getAccountEnvelope,
  getAccountEnvelopes,
  getEnvelopeRules,
  saveAccountEnvelope,
  saveEnvelopeRuleSet,
} from "@/adapters";
import { QueryKeys } from "@/lib/query-keys";
import type {
  AccountEnvelopeOverview,
  EnvelopeFacts,
  EnvelopeRule,
  EnvelopeRuleSet,
} from "@/lib/types";

export function useAccountEnvelopes() {
  return useQuery<AccountEnvelopeOverview[], Error>({
    queryKey: [QueryKeys.ACCOUNT_ENVELOPES],
    queryFn: getAccountEnvelopes,
  });
}

export function useAccountEnvelope(accountId: string, enabled = true) {
  return useQuery<AccountEnvelopeOverview, Error>({
    queryKey: [QueryKeys.ACCOUNT_ENVELOPES, accountId],
    queryFn: () => getAccountEnvelope(accountId),
    enabled: enabled && !!accountId,
  });
}

export function useEnvelopeRules() {
  return useQuery<EnvelopeRule[], Error>({
    queryKey: [QueryKeys.ENVELOPE_RULES],
    queryFn: getEnvelopeRules,
  });
}

/** Saving or removing an envelope refreshes every envelope view (list and cards). */
export function useEnvelopeMutations() {
  const queryClient = useQueryClient();
  // Latent tax and fees read the envelopes too, and so do the ceiling alerts.
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ACCOUNT_ENVELOPES] }),
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ENVELOPE_FISCAL] }),
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ALERTS] }),
    ]);
  const save = useMutation({
    mutationFn: ({ accountId, facts }: { accountId: string; facts: EnvelopeFacts }) =>
      saveAccountEnvelope(accountId, facts),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: (accountId: string) => deleteAccountEnvelope(accountId),
    onSuccess: refresh,
  });
  return { save, remove };
}

/** Rules change every ceiling: both caches are refreshed. */
export function useEnvelopeRuleMutations() {
  const queryClient = useQueryClient();
  const refresh = (rules: EnvelopeRule[]) => {
    queryClient.setQueryData([QueryKeys.ENVELOPE_RULES], rules);
    return Promise.all([
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ACCOUNT_ENVELOPES] }),
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ENVELOPE_FISCAL] }),
      queryClient.invalidateQueries({ queryKey: [QueryKeys.ALERTS] }),
    ]);
  };
  const save = useMutation({
    mutationFn: (set: EnvelopeRuleSet) => saveEnvelopeRuleSet(set),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: (effectiveFrom: string) => deleteEnvelopeRuleSet(effectiveFrom),
    onSuccess: refresh,
  });
  return { save, remove };
}
