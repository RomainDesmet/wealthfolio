// Le choix de l'année du bilan : l'année en cours est marquée « en cours, au JJ/MM ».
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@wealthfolio/ui/components/ui/select";
import { useTranslation } from "react-i18next";

import { useReportFormat } from "./report-format";
import { yearOf } from "./report-year";

export function ReportYearSelect(props: {
  year: number;
  years: number[];
  todayISO: string;
  onChange: (year: number) => void;
  ariaLabel?: string;
  ariaLabelledBy?: string;
}) {
  const { t } = useTranslation();
  const format = useReportFormat();
  const currentYear = yearOf(props.todayISO);
  const items = props.years.map((year) => ({
    value: String(year),
    label:
      year === currentYear
        ? t("report:toolbar.year_current", { year, date: format.dayMonth(props.todayISO) })
        : String(year),
  }));
  return (
    <Select
      value={String(props.year)}
      items={items}
      onValueChange={(next) => {
        if (next != null) props.onChange(Number(next));
      }}
    >
      <SelectTrigger
        className="w-auto min-w-36"
        aria-label={props.ariaLabel}
        aria-labelledby={props.ariaLabelledBy}
        data-testid="bilan-year-select"
      >
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {items.map((item) => (
          <SelectItem key={item.value} value={item.value}>
            {item.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
