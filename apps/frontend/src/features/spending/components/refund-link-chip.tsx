import { useState } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";
import { Button, Icons, PrivacyAmount, Separator, useDateFormatting } from "@wealthfolio/ui";
import { Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui/components/ui/popover";

import type { RowRefundLink } from "../lib/refund-links";
import type { RefundLinkLine } from "../types/refund-link";

interface RefundLinkChipProps {
  link: RowRefundLink;
  /** Account names, to tell lines of different accounts apart. */
  accountName: (accountId: string) => string | undefined;
  appTimezone?: string;
  /** Refund side: choose its purchases again. */
  onEdit?: () => void;
  /** Refund side: unlink it. */
  onUnlink?: () => void;
  className?: string;
}

/**
 * Marks a linked refund, or a purchase a refund pays back. Opening it shows
 * the other side of the link — the purchases, or the refunds with what is left
 * to pay.
 */
export function RefundLinkChip({
  link,
  accountName,
  appTimezone,
  onEdit,
  onUnlink,
  className,
}: RefundLinkChipProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const isRefund = link.kind === "refund";
  const label = isRefund
    ? t("spending:refundLinks.chipRefund", { count: link.originals.length })
    : link.net <= 0
      ? t("spending:refundLinks.chipFullyRefunded")
      : t("spending:refundLinks.chipPurchase");
  const ariaLabel = isRefund
    ? t("spending:refundLinks.showPurchases")
    : t("spending:refundLinks.showRefunds");

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <button
            type="button"
            aria-label={ariaLabel}
            data-row-click-ignore
            className={cn(
              "bg-muted/60 hover:bg-muted text-muted-foreground hover:text-foreground inline-flex max-w-[11rem] shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs transition-colors",
              className,
            )}
          />
        }
      >
        <Icons.Link className="size-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{label}</span>
        {!isRefund && (
          <span className="text-success shrink-0 tabular-nums">
            <PrivacyAmount value={link.refunded} currency={link.purchase.currency} />
          </span>
        )}
      </PopoverTrigger>
      <PopoverContent className="w-80 p-0" align="start" sideOffset={6} data-row-click-ignore>
        {isRefund ? (
          <div className="flex flex-col">
            <div className="px-3 pt-3 pb-2">
              <p className="text-sm font-medium">
                {t("spending:refundLinks.purchasesTitle", { count: link.originals.length })}
              </p>
              <p className="text-muted-foreground text-xs">
                {t("spending:refundLinks.purchasesHint")}
              </p>
            </div>
            <ul className="space-y-0.5 px-1.5 pb-2">
              {link.originals.map((original) => (
                <LinkedLine
                  key={original.id}
                  line={original}
                  accountName={accountName}
                  appTimezone={appTimezone}
                  sign="-"
                  detail={
                    link.originals.length > 1 ? (
                      <>
                        {t("spending:refundLinks.refundPart")}{" "}
                        <PrivacyAmount value={original.refunded} currency={original.currency} />
                      </>
                    ) : null
                  }
                />
              ))}
            </ul>
            {(onEdit || onUnlink) && (
              <>
                <Separator />
                <div className="flex items-center justify-end gap-1 p-1.5">
                  {onEdit && (
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setOpen(false);
                        onEdit();
                      }}
                    >
                      <Icons.Pencil className="me-1.5 size-3.5" aria-hidden="true" />
                      {t("spending:refundLinks.change")}
                    </Button>
                  )}
                  {onUnlink && (
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setOpen(false);
                        onUnlink();
                      }}
                    >
                      <Icons.Unlink className="me-1.5 size-3.5" aria-hidden="true" />
                      {t("spending:refundLinks.unlink")}
                    </Button>
                  )}
                </div>
              </>
            )}
          </div>
        ) : (
          <div className="flex flex-col">
            <div className="px-3 pt-3 pb-2">
              <p className="text-sm font-medium">
                {t("spending:refundLinks.refundsTitle", { count: link.refunds.length })}
              </p>
            </div>
            <ul className="space-y-0.5 px-1.5 pb-2">
              {link.refunds.map((refund) => (
                <LinkedLine
                  key={refund.line.id}
                  line={refund.line}
                  accountName={accountName}
                  appTimezone={appTimezone}
                  sign="+"
                  amount={refund.refunded}
                />
              ))}
            </ul>
            <Separator />
            <PurchaseNet
              paid={link.paid}
              refunded={link.refunded}
              net={link.net}
              currency={link.purchase.currency}
            />
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}

/** « Payé 80 € · Remboursé 56 € · Net 24 € » for a purchase with refunds. */
export function PurchaseNet({
  paid,
  refunded,
  net,
  currency,
  className,
}: {
  paid: number;
  refunded: number;
  net: number;
  currency: string;
  className?: string;
}) {
  const { t } = useTranslation();
  return (
    <dl className={cn("grid grid-cols-3 gap-2 p-3 text-center", className)}>
      <div className="space-y-0.5">
        <dt className="text-muted-foreground text-xs">{t("spending:refundLinks.paid")}</dt>
        <dd className="text-sm font-medium tabular-nums">
          <PrivacyAmount value={paid} currency={currency} />
        </dd>
      </div>
      <div className="space-y-0.5">
        <dt className="text-muted-foreground text-xs">{t("spending:refundLinks.refunded")}</dt>
        <dd className="text-success text-sm font-medium tabular-nums">
          <PrivacyAmount value={refunded} currency={currency} />
        </dd>
      </div>
      <div className="space-y-0.5">
        <dt className="text-muted-foreground text-xs">{t("spending:refundLinks.net")}</dt>
        <dd className="text-sm font-semibold tabular-nums">
          <PrivacyAmount value={net} currency={currency} />
        </dd>
      </div>
    </dl>
  );
}

function LinkedLine({
  line,
  accountName,
  appTimezone,
  sign,
  amount = line.amount,
  detail,
}: {
  line: RefundLinkLine;
  accountName: (accountId: string) => string | undefined;
  appTimezone?: string;
  sign: "+" | "-";
  amount?: number;
  detail?: React.ReactNode;
}) {
  const { formatDate } = useDateFormatting();
  const date = formatDate(line.activityDate, {
    day: "numeric",
    month: "short",
    year: "numeric",
    ...(appTimezone ? { timeZone: appTimezone } : {}),
  });
  const account = accountName(line.accountId);
  return (
    <li className="flex items-start gap-3 rounded-md px-1.5 py-1.5">
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm">{line.notes?.trim() || "—"}</p>
        <p className="text-muted-foreground truncate text-xs">
          {date}
          {account ? ` · ${account}` : ""}
        </p>
        {detail && <p className="text-muted-foreground text-xs">{detail}</p>}
      </div>
      <span
        className={cn(
          "shrink-0 text-sm font-medium tabular-nums",
          sign === "-" ? "text-destructive" : "text-success",
        )}
      >
        {sign}
        <PrivacyAmount value={amount} currency={line.currency} />
      </span>
    </li>
  );
}
