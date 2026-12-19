import { useMonthsFormat } from "@/features/treasury/hooks/use-months-format";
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
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { type Icon } from "@wealthfolio/ui/components/ui/icons";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { useFinancialProfile } from "../hooks/use-financial-profile";
import { NEUTRAL_COLOR } from "../lib/profile";
import type { AllocationGroup } from "../types";
import type { FinancialProfile } from "../types";
import { InfoTitle } from "./info-title";

interface ProfileCardProps {
  /** Opens the asset class breakdown, the allocation line's detail. */
  onOpenAllocation?: () => void;
  /** The Overview shows a narrower scope: say the profile reads every account. */
  narrowedScope?: boolean;
  /** Each family's color in the class chart, so the dots match its slices. */
  allocationColors?: Partial<Record<AllocationGroup, string>>;
}

/** Insights › Overview: one line per figure, each leading to the screen that computes it. */
export function ProfileCard({
  onOpenAllocation,
  narrowedScope = false,
  allocationColors,
}: ProfileCardProps) {
  const { data, isLoading, isError } = useFinancialProfile();
  if (isError) return null;
  return (
    <ProfileView
      profile={data}
      isLoading={isLoading}
      onOpenAllocation={onOpenAllocation}
      narrowedScope={narrowedScope}
      allocationColors={allocationColors}
    />
  );
}

export function ProfileView({
  profile,
  isLoading,
  onOpenAllocation,
  narrowedScope,
  allocationColors,
}: ProfileCardProps & { profile?: FinancialProfile; isLoading: boolean }) {
  const { t } = useTranslation();
  return (
    <Card className="mb-4" data-testid="financial-profile-card">
      <CardHeader className="flex-row items-center justify-between gap-3 pb-1">
        <InfoTitle title={t("profile:card.title")}>
          <p>{t("profile:card.description")}</p>
        </InfoTitle>
        {narrowedScope && (
          <span className="text-muted-foreground text-xs">{t("profile:card.allAccounts")}</span>
        )}
      </CardHeader>
      <CardContent className="pb-3">
        {isLoading || !profile ? (
          <div className="grid gap-x-6 gap-y-2 lg:grid-cols-2">
            {[0, 1, 2, 3, 4].map((index) => (
              <Skeleton key={index} className="h-9 w-full" />
            ))}
          </div>
        ) : (
          <div className="grid gap-x-6 lg:grid-cols-2">
            <AllocationLine profile={profile} onOpen={onOpenAllocation} colors={allocationColors} />
            <RiskLine profile={profile} />
            <ReserveLine profile={profile} />
            <DebtLine profile={profile} />
            <ConcentrationLine profile={profile} />
          </div>
        )}
      </CardContent>
    </Card>
  );
}

const LINE_CLASS =
  "group hover:bg-muted/50 -mx-2 flex min-h-10 w-[calc(100%+1rem)] flex-wrap items-center gap-x-3 gap-y-0.5 rounded-md px-2 py-1.5 text-start transition-colors";

interface LineProps {
  icon: Icon;
  label: string;
  value: ReactNode;
  hint: ReactNode;
  /** A route, or an action for a detail on the same page. */
  to?: string;
  onClick?: () => void;
  testId: string;
}

function Line({ icon: LineIcon, label, value, hint, to, onClick, testId }: LineProps) {
  const content = (
    <>
      <span className="text-muted-foreground flex min-w-40 items-center gap-2 text-sm">
        <LineIcon className="size-4 shrink-0" aria-hidden="true" />
        {label}
      </span>
      <span className="ms-auto flex min-w-0 items-center gap-1.5 text-sm font-medium tabular-nums">
        {value}
        <Icons.ChevronRight
          className="text-muted-foreground/40 group-hover:text-muted-foreground size-3.5 shrink-0 transition-colors rtl:rotate-180"
          aria-hidden="true"
        />
      </span>
    </>
  );
  const trigger = to ? (
    <Link to={to} className={LINE_CLASS} data-testid={testId} />
  ) : (
    <button type="button" onClick={onClick} className={LINE_CLASS} data-testid={testId} />
  );
  return (
    <Tooltip>
      <TooltipTrigger delay={400} render={trigger}>
        {content}
      </TooltipTrigger>
      <TooltipContent className="w-[min(18rem,calc(100vw-2rem))] text-xs leading-snug">
        {hint}
      </TooltipContent>
    </Tooltip>
  );
}

const Muted = ({ children }: { children: ReactNode }) => (
  <span className="text-muted-foreground font-normal">{children}</span>
);

function AllocationLine({
  profile,
  onOpen,
  colors = {},
}: {
  profile: FinancialProfile;
  onOpen?: () => void;
  colors?: Partial<Record<AllocationGroup, string>>;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  // A family under half a percent would read "0 %": left out of the line, kept in the detail.
  const shares = (profile.allocation?.shares ?? []).filter((share) => share.share >= 0.005);
  return (
    <Line
      icon={Icons.PieChart}
      label={t("profile:card.allocation")}
      testId="profile-allocation"
      onClick={onOpen}
      to={onOpen ? undefined : "/insights?tab=overview"}
      hint={t("profile:card.allocationHint")}
      value={
        shares.length === 0 ? (
          <Muted>{t("profile:card.nothingHeld")}</Muted>
        ) : (
          <span className="flex min-w-0 flex-wrap justify-end gap-x-2.5 gap-y-0.5">
            {shares.map((share) => (
              <span key={share.group} className="inline-flex items-center gap-1 whitespace-nowrap">
                <span
                  className="size-2 shrink-0 rounded-full"
                  style={{ background: colors[share.group] ?? NEUTRAL_COLOR }}
                  aria-hidden="true"
                />
                <span className="text-muted-foreground font-normal">
                  {t(`profile:groups.${share.group}`)}
                </span>
                {numbers.formatPercent(share.share, { digits: 0 })}
              </span>
            ))}
          </span>
        )
      }
    />
  );
}

function RiskLine({ profile }: { profile: FinancialProfile }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();
  const risk = profile.risk;
  const percent = (value: number | null) =>
    value == null ? "—" : numbers.formatPercent(value, { digits: 1 });
  const period =
    risk?.from && risk.to
      ? dates.formatCalendarDateRange(risk.from, risk.to, {
          day: "numeric",
          month: "short",
          year: "numeric",
        })
      : "";
  return (
    <Line
      icon={Icons.Activity2}
      label={t("profile:card.risk")}
      testId="profile-risk"
      to="/insights?tab=performance"
      hint={risk ? t("profile:card.riskHint", { period }) : t("profile:card.riskNone")}
      value={
        risk ? (
          <span className="whitespace-nowrap">
            <Muted>{t("profile:card.volatility")}</Muted> {percent(risk.volatility)}
            <Muted> · {t("profile:card.drawdown")}</Muted> {percent(risk.maxDrawdown)}
          </span>
        ) : (
          <Muted>{t("profile:card.notMeasured")}</Muted>
        )
      }
    />
  );
}

function ReserveLine({ profile }: { profile: FinancialProfile }) {
  const { t } = useTranslation();
  const formatMonths = useMonthsFormat();
  const months = profile.reserve?.monthsCovered;
  return (
    <Line
      icon={Icons.PiggyBank}
      label={t("profile:card.reserve")}
      testId="profile-reserve"
      to="/dashboard?tab=treasury"
      hint={months != null ? t("profile:card.reserveHint") : t("profile:card.reserveNone")}
      value={
        months != null ? (
          t("profile:card.reserveValue", { months: formatMonths(months) })
        ) : (
          <Muted>{t("profile:card.notMeasured")}</Muted>
        )
      }
    />
  );
}

function DebtLine({ profile }: { profile: FinancialProfile }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const debt = profile.debt;
  const reference = numbers.formatPercent(debt.reference, { digits: 0 });
  const value =
    debt.loans.length === 0 ? (
      <>
        {numbers.formatPercent(0, { digits: 0 })} <Muted>· {t("profile:card.noDebt")}</Muted>
      </>
    ) : debt.ratio == null ? (
      <Muted>{t("profile:card.noIncome")}</Muted>
    ) : (
      <span className={cn(debt.ratio > debt.reference && "text-warning")}>
        {numbers.formatPercent(debt.ratio, { digits: 1 })}{" "}
        <Muted>· {t("profile:debt.referenceShort", { value: reference })}</Muted>
      </span>
    );
  return (
    <Line
      icon={Icons.Percent}
      label={t("profile:card.debt")}
      testId="profile-debt"
      to="/holdings?tab=liabilities"
      hint={t("profile:card.debtHint", { value: reference })}
      value={value}
    />
  );
}

function ConcentrationLine({ profile }: { profile: FinancialProfile }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const score = profile.concentration;
  const digits = score && score.effectiveLines < 10 ? 1 : 0;
  const scrollToCard = () =>
    document
      .querySelector('[data-widget-id="concentration"]')
      ?.scrollIntoView({ behavior: "smooth", block: "start" });
  return (
    <Line
      icon={Icons.Target}
      label={t("profile:card.concentration")}
      testId="profile-concentration"
      onClick={scrollToCard}
      hint={
        score
          ? t("profile:card.concentrationHint", {
              lines: score.lines,
              share: numbers.formatPercent(score.topTenShare, { digits: 0 }),
            })
          : t("profile:card.concentrationNone")
      }
      value={
        score ? (
          <span className="whitespace-nowrap">
            ≈{" "}
            {numbers.formatDecimal(score.effectiveLines, {
              minimumFractionDigits: digits,
              maximumFractionDigits: digits,
            })}{" "}
            <Muted>
              {t("insights:highlights.score.equal_lines", {
                count: Math.max(1, Math.round(score.effectiveLines)),
              })}
            </Muted>
          </span>
        ) : (
          <Muted>{t("profile:card.notMeasured")}</Muted>
        )
      }
    />
  );
}
