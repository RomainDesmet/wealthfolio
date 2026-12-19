import { flattenTaxonomy } from "@/features/spending/components/quick-categorize-popover";
import {
  useTreasurySettings,
  useUpdateTreasurySettings,
} from "@/features/treasury/hooks/use-treasury-settings";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { Button, cn, Icons } from "@wealthfolio/ui";
import { Checkbox } from "@wealthfolio/ui/components/ui/checkbox";
import { Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui/components/ui/popover";
import { useId, useMemo } from "react";
import { useTranslation } from "react-i18next";

import { nextExcludedIncome } from "../lib/income-categories";
import { UNCATEGORIZED_INCOME } from "../types";

const INCOME_TAXONOMY = "income_sources";

/**
 * "Income counted: all" — opens the income categories, each one ticked when the debt ratio
 * counts it. Unticking one (a loan paid out, health refunds, a gross turnover…) leaves it
 * out of the ratio's income only: the Spending and Treasury figures keep it.
 */
export function IncomeCategoriesPicker() {
  const { t } = useTranslation();
  const { settings } = useTreasurySettings();
  const update = useUpdateTreasurySettings();
  const income = useTaxonomy(INCOME_TAXONOMY);
  const excluded = settings.debtRatioExcludedIncome;
  const options = useMemo(
    () => flattenTaxonomy(INCOME_TAXONOMY, income.data?.categories ?? [], "Income"),
    [income.data?.categories],
  );
  const label = (id: string, name: string) => getCategoryLabel(t, INCOME_TAXONOMY, id, name);
  const excludedNames = excluded.map((id) =>
    id === UNCATEGORIZED_INCOME
      ? t("profile:debt.incomePicker.uncategorized")
      : label(id, options.find((option) => option.category.id === id)?.category.name ?? id),
  );
  const toggle = (id: string, counted: boolean) => {
    const parents = Object.fromEntries(
      options.map((option) => [option.category.id, option.parent?.id ?? null]),
    );
    update.mutate({
      debtRatioExcludedIncome: nextExcludedIncome(excluded, id, counted, parents),
    });
  };
  return (
    <Popover>
      <PopoverTrigger
        render={
          <Button
            variant="ghost"
            size="sm"
            className="text-muted-foreground hover:text-foreground -ms-2 h-7 max-w-full gap-1.5 px-2 text-xs font-normal"
            data-testid="income-categories-trigger"
          />
        }
      >
        <Icons.Settings2 className="size-3.5 shrink-0" aria-hidden="true" />
        <span className="truncate">
          {excluded.length === 0
            ? t("profile:debt.incomePicker.all")
            : t("profile:debt.incomePicker.allBut", { categories: excludedNames.join(", ") })}
        </span>
      </PopoverTrigger>
      <PopoverContent
        className="w-[min(20rem,calc(100vw-2rem))] space-y-2 text-xs leading-snug"
        side="bottom"
        align="start"
      >
        <p className="font-medium">{t("profile:debt.incomePicker.title")}</p>
        <p className="text-muted-foreground">{t("profile:debt.incomePicker.description")}</p>
        <ul className="max-h-72 space-y-0.5 overflow-y-auto">
          {options.map((option) => {
            const parentOut = option.parent != null && excluded.includes(option.parent.id);
            return (
              <IncomeRow
                key={option.category.id}
                label={label(option.category.id, option.category.name)}
                counted={!parentOut && !excluded.includes(option.category.id)}
                disabled={parentOut || update.isPending}
                indent={option.parent != null}
                onChange={(counted) => toggle(option.category.id, counted)}
              />
            );
          })}
          <IncomeRow
            label={t("profile:debt.incomePicker.uncategorized")}
            counted={!excluded.includes(UNCATEGORIZED_INCOME)}
            disabled={update.isPending}
            indent={false}
            onChange={(counted) => toggle(UNCATEGORIZED_INCOME, counted)}
          />
        </ul>
      </PopoverContent>
    </Popover>
  );
}

function IncomeRow({
  label,
  counted,
  disabled,
  indent,
  onChange,
}: {
  label: string;
  counted: boolean;
  disabled: boolean;
  indent: boolean;
  onChange: (counted: boolean) => void;
}) {
  const id = useId();
  return (
    <li>
      <label
        htmlFor={id}
        className={cn(
          "hover:bg-muted/60 flex cursor-pointer items-center gap-2 rounded-md px-1.5 py-1 transition-colors",
          indent && "ms-5",
          disabled && "cursor-default opacity-60",
        )}
      >
        <Checkbox
          id={id}
          checked={counted}
          disabled={disabled}
          onCheckedChange={(checked) => onChange(checked === true)}
        />
        <span className="min-w-0 truncate">{label}</span>
      </label>
    </li>
  );
}
