import { HOVER_SLOT } from "@/lib/hover-slot";
import {
  Badge,
  Button,
  Icons,
  Spinner,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@wealthfolio/ui";
import { cn } from "@wealthfolio/ui/lib/utils";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";

import { useAlertFormatters } from "../hooks/use-alert-formatters";
import { KIND_LABEL_KEYS, LINK_LABEL_KEYS, alertText } from "../lib/alert-text";
import type { Alert, AlertKind, AlertSeverity } from "../types";

export const KIND_ICONS: Record<AlertKind, keyof typeof Icons> = {
  low_balance: "Wallet",
  unusual_spending: "ShoppingBag",
  large_debit: "CreditCard",
  goal_compromised: "Target",
  envelope_nearly_full: "PiggyBank",
  concentration: "PieChart",
  stale_account: "Clock",
};

/** The Health Center's severity colours. */
export const SEVERITY_TEXT: Record<AlertSeverity, string> = {
  ERROR: "text-destructive-subtle-foreground",
  WARNING: "text-warning-subtle-foreground",
  INFO: "text-muted-foreground",
};

interface AlertRowProps {
  alert: Alert;
  /** Dismissed alerts offer to show them again instead. */
  dismissed?: boolean;
  onDismiss?: () => void;
  onRestore?: () => void;
  isPending?: boolean;
}

/** One alert: what it says, its figures, the screen that shows them. */
export function AlertRow({ alert, dismissed, onDismiss, onRestore, isPending }: AlertRowProps) {
  // Goal statuses and built-in category names read as on their own screens.
  const { t } = useTranslation(["alerts", "goals", "taxonomies"]);
  const navigate = useNavigate();
  const formatters = useAlertFormatters();
  const { title, detail } = alertText(t, alert, formatters);
  const KindIcon = Icons[KIND_ICONS[alert.kind]];
  const kindLabel = t(KIND_LABEL_KEYS[alert.kind]);
  const linkLabel = t(LINK_LABEL_KEYS[alert.kind]);

  return (
    <div
      role="link"
      tabIndex={0}
      aria-label={`${title}. ${detail}. ${linkLabel}`}
      className={cn(
        "group/row hover:bg-muted/50 flex cursor-pointer items-center gap-3 px-3 py-2.5 transition-colors",
        dismissed && "opacity-70 hover:opacity-100",
      )}
      onClick={() => navigate(alert.link)}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) navigate(alert.link);
      }}
    >
      <span
        className={cn(
          "flex size-8 shrink-0 items-center justify-center rounded-full bg-current/12 transition-transform group-hover/row:scale-105",
          SEVERITY_TEXT[alert.severity],
        )}
        aria-hidden="true"
      >
        <KindIcon className="size-4" />
      </span>

      <div className="min-w-0 flex-1">
        <p className="line-clamp-3 text-sm font-medium sm:line-clamp-1" title={title}>
          {title}
        </p>
        <p
          className="text-muted-foreground mt-0.5 line-clamp-2 text-xs sm:line-clamp-1"
          title={detail}
        >
          {detail}
        </p>
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {/* On a phone the text needs the room; the icon names the kind. */}
        <Badge
          variant="outline"
          className="text-muted-foreground text-2xs hidden h-6 gap-1 px-2 font-normal md:inline-flex"
        >
          <KindIcon className="h-3 w-3" />
          {kindLabel}
        </Badge>

        {dismissed ? (
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  size="icon"
                  variant="ghost"
                  className="text-muted-foreground hover:text-foreground h-7 w-7"
                  aria-label={t("alerts:actions.restore")}
                  disabled={isPending}
                  onClick={(event: React.MouseEvent) => {
                    event.stopPropagation();
                    onRestore?.();
                  }}
                />
              }
            >
              {isPending ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <Icons.Eye className="h-3.5 w-3.5" />
              )}
            </TooltipTrigger>
            <TooltipContent side="top">{t("alerts:actions.restore")}</TooltipContent>
          </Tooltip>
        ) : (
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  size="icon"
                  variant="ghost"
                  // Shown on touch screens, which can't hover to reveal it.
                  className={cn("text-muted-foreground hover:text-foreground h-7 w-7", HOVER_SLOT)}
                  aria-label={t("alerts:actions.dismiss")}
                  disabled={isPending}
                  onClick={(event: React.MouseEvent) => {
                    event.stopPropagation();
                    onDismiss?.();
                  }}
                />
              }
            >
              {isPending ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <Icons.EyeOff className="h-3.5 w-3.5" />
              )}
            </TooltipTrigger>
            <TooltipContent side="top">{t("alerts:actions.dismiss")}</TooltipContent>
          </Tooltip>
        )}

        {/* The row opens the screen that shows the figure. */}
        <Tooltip>
          <TooltipTrigger
            render={
              <span className="text-muted-foreground group-hover/row:text-foreground flex h-7 w-5 items-center justify-center transition-[color,translate] group-hover/row:translate-x-0.5 rtl:group-hover/row:-translate-x-0.5" />
            }
          >
            <Icons.ChevronRight className="h-4 w-4 rtl:rotate-180" />
          </TooltipTrigger>
          <TooltipContent side="top">{linkLabel}</TooltipContent>
        </Tooltip>
      </div>
    </div>
  );
}
