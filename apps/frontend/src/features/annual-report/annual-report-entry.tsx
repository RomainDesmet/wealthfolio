// Les deux portes du bilan : un bouton sur l'onglet Valeur nette du tableau de bord, et une
// carte dans Réglages › Sauvegarde et export.
import { FileTextIcon } from "@phosphor-icons/react/dist/csr/FileText";
import { buttonVariants, cn } from "@wealthfolio/ui";
import { Card, CardContent, CardHeader } from "@wealthfolio/ui/components/ui/card";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { useSettingsContext } from "@/lib/settings-provider";
import { BackupCardHeader } from "@/pages/settings/exports/backup-ui";

import { ReportYearSelect } from "./report-year-select";
import { annualReportHref, defaultReportYear, selectableYears } from "./report-year";
import { useCanPrint } from "./use-can-print";
import { useReportStart } from "./use-report-start";

/**
 * « Bilan de l'année » dans l'en-tête de l'onglet Valeur nette : la dernière année
 * complète. Absent de l'application mobile, qui ne sait pas imprimer.
 */
export function AnnualReportButton() {
  const { t } = useTranslation();
  const canPrint = useCanPrint();
  if (!canPrint) return null;
  return (
    <Link
      to={annualReportHref()}
      className={cn(buttonVariants({ variant: "secondary", size: "xs" }), "rounded-full")}
      aria-label={t("report:entry.button")}
      title={t("report:entry.button_hint")}
      data-testid="annual-report-button"
    >
      <FileTextIcon className="size-4" weight="duotone" aria-hidden />
      <span className="max-sm:hidden">{t("report:entry.button")}</span>
    </Link>
  );
}

/**
 * La carte de Réglages › Sauvegarde et export : choisir l'année, ouvrir le bilan. Absente
 * de l'application mobile, comme le bouton.
 */
export function AnnualReportCard() {
  const canPrint = useCanPrint();
  return canPrint ? <AnnualReportCardContent /> : null;
}

function AnnualReportCardContent() {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const todayISO = formatZonedDateKey(new Date(), settings?.timezone);
  const { startDate } = useReportStart();
  const years = selectableYears(todayISO, startDate);
  const [picked, setYear] = useState<number | null>(null);
  const year = picked ?? defaultReportYear(todayISO, startDate);

  return (
    <Card className="overflow-hidden" data-testid="annual-report-card">
      <CardHeader className="space-y-4 p-5 sm:p-6">
        <BackupCardHeader
          icon={<FileTextIcon weight="duotone" aria-hidden />}
          title={t("report:entry.card_title")}
          subtitle={
            <p className="text-muted-foreground text-sm">{t("report:entry.card_subtitle")}</p>
          }
          action={
            <Link
              to={annualReportHref(year)}
              className={cn(buttonVariants({ size: "sm" }), "pointer-coarse:h-11")}
            >
              <FileTextIcon className="size-4" weight="duotone" aria-hidden />
              {t("report:entry.open")}
            </Link>
          }
        />
      </CardHeader>
      <CardContent className="space-y-2 border-t p-5 sm:p-6">
        <div className="flex flex-wrap items-center gap-3">
          <span className="text-sm font-medium" id="annual-report-year-label">
            {t("report:entry.year")}
          </span>
          <ReportYearSelect
            year={year}
            years={years}
            todayISO={todayISO}
            ariaLabelledBy="annual-report-year-label"
            onChange={setYear}
          />
        </div>
        <p className="text-muted-foreground text-sm">{t("report:entry.card_hint")}</p>
      </CardContent>
    </Card>
  );
}
