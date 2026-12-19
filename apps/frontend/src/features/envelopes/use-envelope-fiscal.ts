import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import {
  getAssetOngoingCharges,
  getEnvelopeFiscalOverview,
  readProviderOngoingCharges,
  saveAssetOngoingCharges,
  saveEnvelopeFiscalSettings,
} from "@/adapters";
import { usePersistentState } from "@/hooks/use-persistent-state";
import { QueryKeys } from "@/lib/query-keys";

import type { AssetOngoingCharges, FiscalOverview, FiscalSettings } from "./fiscal-types";

/** Latent tax and fees of every active account (one read for the tab, the cards and the net worth). */
export function useEnvelopeFiscal(enabled = true) {
  return useQuery<FiscalOverview, Error>({
    queryKey: [QueryKeys.ENVELOPE_FISCAL],
    queryFn: getEnvelopeFiscalOverview,
    enabled,
  });
}

export function useFiscalSettingsMutation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (settings: FiscalSettings) => saveEnvelopeFiscalSettings(settings),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [QueryKeys.ENVELOPE_FISCAL] }),
  });
}

export function useAssetOngoingCharges(assetId: string, enabled = true) {
  return useQuery<AssetOngoingCharges, Error>({
    queryKey: [QueryKeys.ASSET_ONGOING_CHARGES, assetId],
    queryFn: () => getAssetOngoingCharges(assetId),
    enabled: enabled && !!assetId,
  });
}

export function useAssetOngoingChargesMutation(assetId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (pct: number | null) => saveAssetOngoingCharges(assetId, pct),
    onSuccess: (charges) => {
      queryClient.setQueryData([QueryKeys.ASSET_ONGOING_CHARGES, assetId], charges);
      return queryClient.invalidateQueries({ queryKey: [QueryKeys.ENVELOPE_FISCAL] });
    },
  });
}

/** The provider reads already asked in this session, by key. */
const providerReadsAsked = new Set<string>();

/** Forget the reads asked (tests). */
export function resetProviderReads() {
  providerReadsAsked.clear();
}

/**
 * Once per session, asks the provider for the ongoing charges of the funds
 * whose charges are unknown (`assetIds`, or every fund held), then refreshes
 * the views when it found some. `key` null asks nothing.
 */
export function useProviderChargesRead(key: string | null, assetIds?: string[]) {
  const queryClient = useQueryClient();
  const ids = assetIds?.join("\n");
  useEffect(() => {
    if (!key || providerReadsAsked.has(key)) return;
    providerReadsAsked.add(key);
    readProviderOngoingCharges(ids?.split("\n"))
      .then((result) => {
        if (result.read === 0) return;
        void queryClient.invalidateQueries({ queryKey: [QueryKeys.ENVELOPE_FISCAL] });
        void queryClient.invalidateQueries({ queryKey: [QueryKeys.ASSET_ONGOING_CHARGES] });
      })
      .catch(() => {
        // Not asked again this session: a read that timed out would start
        // a new batch at every display. The server retries failed funds the
        // next day; the charges stay unknown meanwhile.
      });
  }, [key, ids, queryClient]);
}

export type NetWorthTaxView = "BEFORE" | "AFTER";

/**
 * The chosen view and the latent tax to subtract, in the net worth's
 * currency; `latentTax` is null when there is none to show (no envelope, or
 * the base currency could not be reached).
 */
export function useNetWorthTaxView(currency: string) {
  const [view, setView] = usePersistentState<NetWorthTaxView>("networth-tax-view", "BEFORE");
  const { data } = useEnvelopeFiscal();
  const latentTax =
    data?.baseCurrency === currency && data.latentTaxBase != null && data.latentTaxBase > 0
      ? data.latentTaxBase
      : null;
  return {
    view: latentTax == null ? ("BEFORE" as const) : view,
    setView,
    latentTax,
    valuedOn: data?.today,
  };
}
