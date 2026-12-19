// Net worth « avant / après impôt latent »: today's latent tax estimate of
// every account, subtracted from the net worth shown.
import { useTranslation } from "react-i18next";

import { PrivacyAmount } from "@wealthfolio/ui";
import { AnimatedToggleGroup } from "@wealthfolio/ui/components/ui/animated-toggle-group";

import { InfoTip } from "./fiscal-details";
import type { NetWorthTaxView } from "./use-envelope-fiscal";

export function NetWorthTaxToggle({
  view,
  onChange,
  latentTax,
  currency,
}: {
  view: NetWorthTaxView;
  onChange: (view: NetWorthTaxView) => void;
  latentTax: number;
  currency: string;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center gap-2 pt-1">
      <AnimatedToggleGroup<NetWorthTaxView>
        size="xs"
        rounded="lg"
        items={[
          { value: "BEFORE", label: t("settings:envelopes.fiscal.net_worth.before") },
          { value: "AFTER", label: t("settings:envelopes.fiscal.net_worth.after") },
        ]}
        value={view}
        onValueChange={onChange}
        aria-label={t("settings:envelopes.fiscal.net_worth.label")}
      />
      <InfoTip
        className="text-muted-foreground text-xs"
        content={t("settings:envelopes.fiscal.net_worth.tooltip")}
      >
        {view === "AFTER" ? (
          <>
            {t("settings:envelopes.fiscal.net_worth.minus")}{" "}
            <PrivacyAmount value={latentTax} currency={currency} />
          </>
        ) : (
          t("settings:envelopes.fiscal.net_worth.what")
        )}
      </InfoTip>
    </div>
  );
}
