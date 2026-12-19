import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { DashboardCard } from "@/components/dashboard-card";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useNumberFormatting } from "@wealthfolio/ui";

import type { TreasuryAccount, TreasuryYearCharges } from "../types";
import { SignedAmount } from "./signed-amount";

interface ChargesCardProps {
  charges: TreasuryYearCharges[];
  accounts: TreasuryAccount[];
  currency: string;
}

/**
 * Per calendar year and account: the interest received and the rate it amounts to over the
 * account's average balance, the fees and charges paid, and the taxes taken.
 */
export function ChargesCard({ charges, accounts, currency }: ChargesCardProps) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const names = useMemo(
    () => new Map(accounts.map((account) => [account.id, account.name])),
    [accounts],
  );
  const years = useMemo(() => {
    const byYear = new Map<number, TreasuryYearCharges[]>();
    for (const row of charges) byYear.set(row.year, [...(byYear.get(row.year) ?? []), row]);
    return [...byYear.entries()].sort(([a], [b]) => b - a);
  }, [charges]);

  return (
    <DashboardCard title={t("treasury:charges.title")}>
      {charges.length === 0 ? (
        <p className="text-muted-foreground py-4 text-sm">{t("treasury:charges.empty")}</p>
      ) : (
        <div className="space-y-4" data-testid="treasury-charges">
          {/* Narrow screens: one small block per account. */}
          <div className="space-y-4 @min-[34rem]:hidden">
            {years.map(([year, rows]) => (
              <div key={year}>
                <div className="text-muted-foreground pb-1 text-xs font-semibold">
                  {year}
                  {rows[0]?.partial && (
                    <span className="ml-1 font-normal">{t("treasury:charges.partial")}</span>
                  )}
                </div>
                <ul className="divide-border/60 divide-y">
                  {rows.map((row) => (
                    <li key={row.accountId} className="py-2">
                      <div className="truncate text-sm">
                        {names.get(row.accountId) ?? row.accountId}
                      </div>
                      <dl className="mt-1 grid grid-cols-3 gap-2 text-xs">
                        <div>
                          <dt className="text-muted-foreground">
                            {t("treasury:charges.interest")}
                          </dt>
                          <dd>
                            <Amount value={row.interest} currency={currency} />
                            {row.interest > 0 && row.effectiveRate !== null && !isBalanceHidden && (
                              <span className="text-muted-foreground block">
                                {numbers.formatPercent(row.effectiveRate)}
                              </span>
                            )}
                          </dd>
                        </div>
                        <div>
                          <dt className="text-muted-foreground">{t("treasury:charges.fees")}</dt>
                          <dd>
                            <Amount value={row.fees} currency={currency} />
                          </dd>
                        </div>
                        <div>
                          <dt className="text-muted-foreground">{t("treasury:charges.taxes")}</dt>
                          <dd>
                            <Amount value={row.taxes} currency={currency} />
                          </dd>
                        </div>
                      </dl>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </div>
          {/* Wider: one table, so the years' columns line up. */}
          <div className="hidden overflow-x-auto @min-[34rem]:block">
            <table className="w-full text-sm">
              <thead>
                <tr className="text-muted-foreground text-xs">
                  <th className="py-1 pr-2" />
                  <th className="px-2 py-1 text-end font-medium whitespace-nowrap">
                    {t("treasury:charges.interest")}
                  </th>
                  <th className="px-2 py-1 text-end font-medium whitespace-nowrap">
                    {t("treasury:charges.rate")}
                  </th>
                  <th className="px-2 py-1 text-end font-medium whitespace-nowrap">
                    {t("treasury:charges.fees")}
                  </th>
                  <th className="py-1 pl-2 text-end font-medium whitespace-nowrap">
                    {t("treasury:charges.taxes")}
                  </th>
                </tr>
              </thead>
              {years.map(([year, rows]) => {
                const total = rows.reduce(
                  (sum, row) => ({
                    interest: sum.interest + row.interest,
                    fees: sum.fees + row.fees,
                    taxes: sum.taxes + row.taxes,
                  }),
                  { interest: 0, fees: 0, taxes: 0 },
                );
                return (
                  <tbody key={year} className="divide-border/60 divide-y">
                    <tr>
                      <th
                        colSpan={5}
                        className="text-muted-foreground pt-4 pb-1 text-start text-xs font-semibold"
                      >
                        {year}
                        {rows[0]?.partial && (
                          <span className="ml-1 font-normal">{t("treasury:charges.partial")}</span>
                        )}
                      </th>
                    </tr>
                    {rows.map((row) => (
                      <tr key={row.accountId} className="hover:bg-muted/40 transition-colors">
                        <td className="w-full max-w-0 truncate py-1.5 pr-2">
                          {names.get(row.accountId) ?? row.accountId}
                        </td>
                        <td className="px-2 py-1.5 text-end">
                          <Amount value={row.interest} currency={currency} />
                        </td>
                        <td
                          className="text-muted-foreground px-2 py-1.5 text-end tabular-nums"
                          title={
                            row.effectiveRate === null || isBalanceHidden
                              ? undefined
                              : t("treasury:charges.rateTitle")
                          }
                        >
                          {row.interest > 0 && row.effectiveRate !== null && !isBalanceHidden ? (
                            numbers.formatPercent(row.effectiveRate)
                          ) : (
                            <span className="text-muted-foreground/60">—</span>
                          )}
                        </td>
                        <td className="px-2 py-1.5 text-end">
                          <Amount value={row.fees} currency={currency} />
                        </td>
                        <td className="py-1.5 pl-2 text-end">
                          <Amount value={row.taxes} currency={currency} />
                        </td>
                      </tr>
                    ))}
                    {rows.length > 1 && (
                      <tr className="font-medium">
                        <td className="py-1.5 pr-2">{t("treasury:charges.total")}</td>
                        <td className="px-2 py-1.5 text-end">
                          <Amount value={total.interest} currency={currency} />
                        </td>
                        <td />
                        <td className="px-2 py-1.5 text-end">
                          <Amount value={total.fees} currency={currency} />
                        </td>
                        <td className="py-1.5 pl-2 text-end">
                          <Amount value={total.taxes} currency={currency} />
                        </td>
                      </tr>
                    )}
                  </tbody>
                );
              })}
            </table>
          </div>
          <p className="text-muted-foreground text-xs leading-snug">{t("treasury:charges.hint")}</p>
        </div>
      )}
    </DashboardCard>
  );
}

function Amount({ value, currency }: { value: number; currency: string }) {
  return value === 0 ? (
    <span className="text-muted-foreground/60">—</span>
  ) : (
    <SignedAmount value={value} currency={currency} showPlus={false} />
  );
}
