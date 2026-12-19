import type { TFunction } from "i18next";

import type { EnvelopeType, Seniority } from "@/lib/types";

export function envelopeTypeLabel(t: TFunction, envelopeType: EnvelopeType): string {
  return t(`settings:envelopes.types.${envelopeType}`);
}

/** « 3 ans et 4 mois », « 4 mois », « 3 ans », « moins d'un mois ». */
export function seniorityDuration(t: TFunction, seniority: Pick<Seniority, "years" | "months">) {
  const years = t("settings:envelopes.seniority.years", { count: seniority.years });
  const months = t("settings:envelopes.seniority.months", { count: seniority.months });
  if (seniority.years > 0 && seniority.months > 0) {
    return t("settings:envelopes.seniority.years_and_months", { years, months });
  }
  if (seniority.years > 0) return years;
  if (seniority.months > 0) return months;
  return t("settings:envelopes.seniority.under_a_month");
}
