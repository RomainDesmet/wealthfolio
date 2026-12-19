import { ExternalLink } from "@/components/external-link";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useMonthLabel } from "@/features/treasury/hooks/use-month-label";
import {
  Card,
  CardContent,
  CardHeader,
  cn,
  Icons,
  Skeleton,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useAmountFormatting,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { type Icon } from "@wealthfolio/ui/components/ui/icons";
import type { ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { useDebtRatio } from "../hooks/use-financial-profile";
import { debtGauge, debtState, endedLoanCount, listedLoans } from "../lib/debt-ratio";
import type { DebtLoan, DebtRatio, IncomeBasis } from "../types";
import { InfoPopover, InfoTitle } from "./info-title";

/** The HCSF's page on its measure for home loans, the reference's official source. */
export const HCSF_SOURCE_URL = "https://www.economie.gouv.fr/hcsf";

const TYPE_ICONS: Record<string, Icon> = {
  mortgage: Icons.House,
  heloc: Icons.HouseLineDuotone,
  auto_loan: Icons.VehicleDuotone,
  student_loan: Icons.GraduationCapDuotone,
  personal_loan: Icons.HandCoinsDuotone,
  credit_card: Icons.LiabilityDuotone,
};

const HIDDEN = "••••";

function useMoney() {
  const amounts = useAmountFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  return (value: number, currency: string) =>
    isBalanceHidden ? HIDDEN : amounts.formatAmount(value, currency);
}

/** Holdings › Liabilities: the debt ratio, its parts and the loans behind it. */
export function DebtRatioCard() {
  const { data, isLoading, isError } = useDebtRatio();
  if (isLoading) return <Skeleton className="mb-6 h-36 w-full rounded-xl" />;
  if (isError || !data) return null;
  return <DebtRatioView debt={data} />;
}

export function DebtRatioView({ debt }: { debt: DebtRatio }) {
  const { t } = useTranslation();
  const state = debtState(debt);
  if (state === "none") return <NoDebt debt={debt} />;
  return (
    <Card className="mb-6" data-testid="debt-ratio-card">
      <CardHeader className="pb-2">
        <InfoTitle title={t("profile:debt.title")}>
          <ReferenceExplanation reference={debt.reference} />
        </InfoTitle>
      </CardHeader>
      <CardContent className="space-y-4">
        <RatioSummary debt={debt} />
        <LoanRows debt={debt} />
        <MissingRates debt={debt} />
      </CardContent>
    </Card>
  );
}

function ReferenceExplanation({ reference }: { reference: number }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  return (
    <>
      <p>{t("profile:debt.info")}</p>
      <p>
        {t("profile:debt.infoReference", {
          value: numbers.formatPercent(reference, { digits: 0 }),
        })}{" "}
        <ExternalLink href={HCSF_SOURCE_URL} className="underline underline-offset-2">
          {t("profile:debt.source")}
        </ExternalLink>
      </p>
    </>
  );
}

/** "Calm" state: nothing owed, and what the ratio would rest on. */
function NoDebt({ debt }: { debt: DebtRatio }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  return (
    <Card className="mb-6" data-testid="debt-ratio-none">
      <CardContent className="flex items-start gap-3 py-4">
        <div className="bg-success/10 text-success flex size-9 shrink-0 items-center justify-center rounded-full">
          <Icons.Check className="size-4" aria-hidden="true" />
        </div>
        <div className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <p className="text-sm font-semibold">
              {t("profile:debt.noDebt", { ratio: numbers.formatPercent(0, { digits: 0 }) })}
            </p>
            <InfoPopover label={t("profile:debt.title")}>
              <ReferenceExplanation reference={debt.reference} />
            </InfoPopover>
          </div>
          <p className="text-muted-foreground text-xs leading-snug">
            {debt.income ? (
              <IncomeSentence income={debt.income} currency={debt.baseCurrency} />
            ) : (
              <NoIncomeSentence />
            )}
          </p>
        </div>
      </CardContent>
    </Card>
  );
}

function IncomeSentence({ income, currency }: { income: IncomeBasis; currency: string }) {
  const money = useMoney();
  const monthLabel = useMonthLabel();
  return (
    <Trans
      i18nKey="profile:debt.noDebtBasis"
      values={{
        amount: money(income.monthlyAverage, currency),
        from: monthLabel(income.from, true),
        to: monthLabel(income.to, true),
      }}
      components={{ accounts: <AccountsHint income={income} /> }}
    />
  );
}

function NoIncomeSentence() {
  const { t } = useTranslation();
  return (
    <>
      {t("profile:debt.noIncome")}{" "}
      <Link to="/settings/spending" className="hover:text-foreground underline underline-offset-2">
        {t("profile:debt.noIncomeLink")}
      </Link>
    </>
  );
}

/** The tracked accounts, named on hover. */
function AccountsHint({ income, children }: { income: IncomeBasis; children?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <Tooltip>
      <TooltipTrigger
        delay={250}
        render={
          <span className="decoration-muted-foreground/50 hover:text-foreground cursor-help underline decoration-dotted underline-offset-2 transition-colors" />
        }
      >
        {children}
      </TooltipTrigger>
      <TooltipContent className="w-[min(18rem,calc(100vw-2rem))] text-xs leading-snug">
        <p className="mb-1 font-medium">{t("profile:debt.accountsTitle")}</p>
        <ul className="space-y-0.5">
          {income.accounts.map((account) => (
            <li key={account.id}>{account.name}</li>
          ))}
        </ul>
      </TooltipContent>
    </Tooltip>
  );
}

function RatioSummary({ debt }: { debt: DebtRatio }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const money = useMoney();
  const monthLabel = useMonthLabel();
  const state = debtState(debt);
  const ratio = debt.ratio ?? 0;
  const above = debt.ratio != null && debt.ratio > debt.reference;
  const gauge = debtGauge(ratio, debt.reference);
  const reference = numbers.formatPercent(debt.reference, { digits: 0 });
  return (
    <div className="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)] md:items-end">
      <div className="space-y-2">
        <div className="flex items-baseline gap-2">
          <span className="text-3xl font-light tabular-nums" data-testid="debt-ratio-value">
            {debt.ratio != null ? numbers.formatPercent(debt.ratio, { digits: 1 }) : "—"}
          </span>
          <span className="text-muted-foreground text-xs">
            {t("profile:debt.referenceShort", { value: reference })}
          </span>
        </div>
        {/* The bar and the bank reference on one scale. */}
        <Tooltip>
          <TooltipTrigger delay={250} render={<div className="cursor-default py-1" />}>
            <div
              className="bg-muted relative h-2 w-full overflow-visible rounded-full"
              role="meter"
              aria-valuemin={0}
              aria-valuemax={Math.round(gauge.span * 100)}
              aria-valuenow={Math.round(ratio * 100)}
              aria-label={t("profile:debt.title")}
            >
              <div
                className={cn(
                  "h-full rounded-full transition-[width] duration-500",
                  above ? "bg-warning" : "bg-primary/80",
                )}
                style={{ width: `${gauge.fill}%` }}
              />
              <div
                className="border-foreground/60 absolute -top-1 h-4 border-l border-dashed"
                style={{ insetInlineStart: `${gauge.mark}%` }}
                data-testid="debt-ratio-mark"
              />
            </div>
          </TooltipTrigger>
          <TooltipContent className="w-[min(18rem,calc(100vw-2rem))] text-xs leading-snug">
            {t("profile:debt.reference", { value: reference })}
          </TooltipContent>
        </Tooltip>
        <p className="text-muted-foreground text-xs">
          {state === "noPayment"
            ? t("profile:debt.noPayment")
            : state === "noIncome"
              ? t("profile:debt.noIncome")
              : state === "zeroIncome" && debt.income
                ? t("profile:debt.zeroIncome", {
                    from: monthLabel(debt.income.from, true),
                    to: monthLabel(debt.income.to, true),
                  })
                : t("profile:debt.reference", { value: reference })}
        </p>
      </div>
      <div className="grid gap-2 sm:grid-cols-3">
        <Part
          label={t("profile:debt.payments")}
          value={t("profile:debt.perMonth", {
            amount: money(debt.monthlyPayments, debt.baseCurrency),
          })}
          hint={t("profile:debt.paymentsHint")}
        />
        <Part
          label={t("profile:debt.income")}
          value={
            debt.income
              ? t("profile:debt.perMonth", {
                  amount: money(debt.income.monthlyAverage, debt.baseCurrency),
                })
              : "—"
          }
          hint={
            debt.income ? (
              <IncomeHint income={debt.income} />
            ) : (
              <span>{t("profile:debt.noIncome")}</span>
            )
          }
        />
        <Part
          label={t("profile:debt.remaining")}
          value={money(debt.remainingCapital, debt.baseCurrency)}
          hint={t("profile:debt.remainingHint")}
        />
      </div>
    </div>
  );
}

function IncomeHint({ income }: { income: IncomeBasis }) {
  const { t } = useTranslation();
  const monthLabel = useMonthLabel();
  return (
    <div className="space-y-1">
      <p>
        {t("profile:debt.incomeBasis", {
          from: monthLabel(income.from, true),
          to: monthLabel(income.to, true),
        })}
      </p>
      <p className="opacity-80">
        {t("profile:debt.incomeAccounts", {
          accounts: income.accounts.map((account) => account.name).join(", "),
        })}
      </p>
    </div>
  );
}

function Part({ label, value, hint }: { label: string; value: string; hint: ReactNode }) {
  return (
    <Tooltip>
      <TooltipTrigger
        delay={250}
        render={
          <div className="hover:bg-muted/60 bg-muted/30 flex min-w-0 cursor-default items-baseline justify-between gap-3 rounded-lg border px-3 py-2 transition-colors sm:block" />
        }
      >
        <div className="text-muted-foreground truncate text-xs">{label}</div>
        <div className="truncate text-sm font-semibold tabular-nums sm:mt-0.5">{value}</div>
      </TooltipTrigger>
      <TooltipContent className="w-[min(18rem,calc(100vw-2rem))] text-xs leading-snug">
        {hint}
      </TooltipContent>
    </Tooltip>
  );
}

function LoanRows({ debt }: { debt: DebtRatio }) {
  const { t } = useTranslation();
  const loans = listedLoans(debt);
  const ended = endedLoanCount(debt);
  if (loans.length === 0 && ended === 0) return null;
  return (
    <div>
      <div className="divide-border divide-y border-t">
        {loans.map((loan) => (
          <LoanRow key={loan.id} loan={loan} baseCurrency={debt.baseCurrency} />
        ))}
      </div>
      {ended > 0 && (
        <p className="text-muted-foreground mt-2 text-xs">
          {t("profile:debt.endedCount", { ended })}
        </p>
      )}
    </div>
  );
}

function LoanRow({ loan, baseCurrency }: { loan: DebtLoan; baseCurrency: string }) {
  const { t } = useTranslation();
  const money = useMoney();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();
  const TypeIcon = TYPE_ICONS[loan.liabilityType ?? ""] ?? Icons.ReceiptDuotone;
  const date = (value: string) =>
    dates.formatCalendarDate(value, { month: "short", year: "numeric" });
  const milestone = loan.renewalDate
    ? t("profile:debt.renewal", { date: date(loan.renewalDate) })
    : loan.endDate
      ? t("profile:debt.endsOn", { date: date(loan.endDate) })
      : null;
  const payment =
    loan.status === "noSchedule"
      ? t("profile:debt.status.noSchedule")
      : loan.monthlyPayment != null
        ? money(loan.monthlyPayment, baseCurrency)
        : "—";
  return (
    <Link
      to={`/holdings/${encodeURIComponent(loan.id)}`}
      className="hover:bg-muted/40 -mx-2 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-md px-2 py-2.5 transition-colors"
    >
      <div className="flex min-w-0 flex-1 basis-48 items-center gap-2.5">
        <div className="bg-muted/60 flex size-8 shrink-0 items-center justify-center rounded-md">
          <TypeIcon size={18} className="text-foreground/80" />
        </div>
        <div className="min-w-0">
          <div className="truncate text-sm font-medium">{loan.name}</div>
          <div className="text-muted-foreground truncate text-xs">
            {[
              loan.annualRate != null
                ? numbers.formatDecimal(loan.annualRate / 100, {
                    style: "percent",
                    maximumFractionDigits: 2,
                  })
                : null,
              milestone,
            ]
              .filter(Boolean)
              .join(" · ")}
          </div>
        </div>
      </div>
      <PaymentCell loan={loan} label={payment} />
      <div className="w-32 text-end">
        <div className="text-sm font-semibold tabular-nums">
          {money(loan.remainingCapital, loan.currency)}
        </div>
        <div className="text-muted-foreground text-xs">{t("profile:debt.remainingShort")}</div>
      </div>
    </Link>
  );
}

/** The monthly payment, and on hover the payment as scheduled. */
function PaymentCell({ loan, label }: { loan: DebtLoan; label: string }) {
  const { t } = useTranslation();
  const money = useMoney();
  const cell = (
    <div className="ms-auto w-36 text-end">
      <div
        className={cn(
          "text-sm tabular-nums",
          loan.status === "noSchedule" ? "text-muted-foreground text-xs" : "font-semibold",
        )}
      >
        {label}
      </div>
      {loan.status !== "noSchedule" && (
        <div className="text-muted-foreground text-xs">{t("profile:debt.monthlyShort")}</div>
      )}
    </div>
  );
  if (loan.paymentAmount == null || !loan.frequency) return cell;
  return (
    <Tooltip>
      <TooltipTrigger delay={250} render={<div className="ms-auto cursor-default" />}>
        {cell}
      </TooltipTrigger>
      <TooltipContent className="w-[min(18rem,calc(100vw-2rem))] text-xs leading-snug">
        {t(`profile:debt.scheduled.${loan.frequency}`, {
          amount: money(loan.paymentAmount, loan.currency),
        })}
        {loan.escrowAmount > 0 &&
          ` ${t("profile:debt.escrowIncluded", { amount: money(loan.escrowAmount, loan.currency) })}`}
      </TooltipContent>
    </Tooltip>
  );
}

function MissingRates({ debt }: { debt: DebtRatio }) {
  const { t } = useTranslation();
  const currencies = debt.calculationQuality.missingFxCurrencies;
  if (currencies.length === 0) return null;
  return (
    <p className="text-muted-foreground text-xs">
      {t("profile:debt.missingRates", { currencies: currencies.join(", ") })}
    </p>
  );
}
