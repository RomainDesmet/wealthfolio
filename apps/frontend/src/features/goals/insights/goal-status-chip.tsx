import type { GoalProgressStatus } from "@/lib/types";
import { Badge, cn } from "@wealthfolio/ui";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { useTranslation } from "react-i18next";
import { statusLabel } from "./insight-text";

const CHIP: Record<
  GoalProgressStatus,
  {
    variant: "success" | "success-subtle" | "info-subtle" | "destructive-subtle" | "secondary";
    icon: typeof Icons.Target;
  }
> = {
  reached: { variant: "success", icon: Icons.CheckCircle },
  ahead: { variant: "success-subtle", icon: Icons.TrendingUp },
  on_track: { variant: "info-subtle", icon: Icons.CircleGauge },
  compromised: { variant: "destructive-subtle", icon: Icons.AlertTriangle },
  undetermined: { variant: "secondary", icon: Icons.HelpCircle },
};

/** « Atteint », « En avance », « En bonne voie » or « Compromis ». */
export function GoalStatusChip({
  status,
  className,
}: {
  status: GoalProgressStatus;
  className?: string;
}) {
  const { t } = useTranslation();
  const { variant, icon: Icon } = CHIP[status];
  return (
    <Badge variant={variant} className={cn("gap-1", className)} data-status={status}>
      <Icon aria-hidden />
      {statusLabel(t, status)}
    </Badge>
  );
}
