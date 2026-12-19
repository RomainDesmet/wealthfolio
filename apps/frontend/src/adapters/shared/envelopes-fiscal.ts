// « Fiscalité et frais »: latent tax and fees of every account, the tab's
// settings, and a fund's ongoing charges.
import type {
  AssetOngoingCharges,
  FiscalOverview,
  FiscalSettings,
  ProviderChargesRead,
} from "@/features/envelopes/fiscal-types";

import { invoke } from "./platform";

export const getEnvelopeFiscalOverview = async (): Promise<FiscalOverview> => {
  return invoke<FiscalOverview>("get_envelope_fiscal_overview", {});
};

export const saveEnvelopeFiscalSettings = async (
  settings: FiscalSettings,
): Promise<FiscalSettings> => {
  return invoke<FiscalSettings>("save_envelope_fiscal_settings", { settings });
};

export const getAssetOngoingCharges = async (assetId: string): Promise<AssetOngoingCharges> => {
  return invoke<AssetOngoingCharges>("get_asset_ongoing_charges", { assetId });
};

export const saveAssetOngoingCharges = async (
  assetId: string,
  ongoingChargesPct: number | null,
): Promise<AssetOngoingCharges> => {
  return invoke<AssetOngoingCharges>("save_asset_ongoing_charges", {
    assetId,
    ongoingChargesPct,
  });
};

/** Ask the provider for the ongoing charges of these funds, or of every fund held, when unknown. */
export const readProviderOngoingCharges = async (
  assetIds?: string[],
): Promise<ProviderChargesRead> => {
  return invoke<ProviderChargesRead>("read_provider_ongoing_charges", { assetIds });
};
