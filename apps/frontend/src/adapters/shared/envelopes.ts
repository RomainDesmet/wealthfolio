// Envelope commands: each account's envelope, its ceiling and the dated rules.
import type {
  AccountEnvelopeOverview,
  EnvelopeFacts,
  EnvelopeRule,
  EnvelopeRuleSet,
} from "@/lib/types";

import { invoke } from "./platform";

export const getAccountEnvelopes = async (): Promise<AccountEnvelopeOverview[]> => {
  return invoke<AccountEnvelopeOverview[]>("get_account_envelopes");
};

export const getAccountEnvelope = async (accountId: string): Promise<AccountEnvelopeOverview> => {
  return invoke<AccountEnvelopeOverview>("get_account_envelope", { accountId });
};

export const saveAccountEnvelope = async (
  accountId: string,
  facts: EnvelopeFacts,
): Promise<AccountEnvelopeOverview> => {
  return invoke<AccountEnvelopeOverview>("save_account_envelope", { accountId, facts });
};

export const deleteAccountEnvelope = async (accountId: string): Promise<void> => {
  return invoke<void>("delete_account_envelope", { accountId });
};

export const getEnvelopeRules = async (): Promise<EnvelopeRule[]> => {
  return invoke<EnvelopeRule[]>("get_envelope_rules");
};

export const saveEnvelopeRuleSet = async (set: EnvelopeRuleSet): Promise<EnvelopeRule[]> => {
  return invoke<EnvelopeRule[]>("save_envelope_rule_set", { set });
};

export const deleteEnvelopeRuleSet = async (effectiveFrom: string): Promise<EnvelopeRule[]> => {
  return invoke<EnvelopeRule[]>("delete_envelope_rule_set", { effectiveFrom });
};
