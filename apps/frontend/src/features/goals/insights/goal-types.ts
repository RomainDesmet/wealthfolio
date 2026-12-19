import type { GoalType } from "@/lib/types";
import { Icons } from "@wealthfolio/ui/components/ui/icons";

/** The French goal types, in the order the new-goal screen offers them. */
export interface GoalTypeDefinition {
  type: GoalType;
  icon: typeof Icons.Target;
  /** Starting target; an emergency fund's follows its months of spending instead. */
  defaultTarget: number;
  /** Months from today to the suggested target date; null for no date. */
  defaultHorizonMonths: number | null;
}

/** An emergency fund starts at six months of spending, the upper end of the usual 3 to 6. */
export const DEFAULT_RESERVE_MONTHS = 6;
/** Keep in sync with MIN/MAX_RESERVE_MONTHS in crates/core/src/goals/goal_insights.rs. */
export const MIN_RESERVE_MONTHS = 1;
export const MAX_RESERVE_MONTHS = 36;

export const GOAL_TYPES: readonly GoalTypeDefinition[] = [
  {
    type: "emergency_fund",
    icon: Icons.ShieldCheck,
    defaultTarget: 0,
    defaultHorizonMonths: 12,
  },
  {
    type: "home",
    icon: Icons.Home,
    defaultTarget: 40_000,
    defaultHorizonMonths: 60,
  },
  {
    type: "education",
    icon: Icons.GraduationCap,
    defaultTarget: 30_000,
    defaultHorizonMonths: 180,
  },
  {
    type: "project",
    icon: Icons.Plane,
    defaultTarget: 8_000,
    defaultHorizonMonths: 24,
  },
  {
    type: "retirement",
    icon: Icons.Target,
    defaultTarget: 0,
    defaultHorizonMonths: null,
  },
  {
    type: "custom_save_up",
    icon: Icons.Wallet,
    defaultTarget: 10_000,
    defaultHorizonMonths: null,
  },
];

export function goalTypeDefinition(type: string): GoalTypeDefinition | undefined {
  return GOAL_TYPES.find((definition) => definition.type === type);
}

/** The translation key of a known type's name; null for a type this version doesn't know
 * (one written by a newer device, or removed), which has no name to show. */
export function goalTypeLabelKey(type: string): string | null {
  return goalTypeDefinition(type) ? `goals:type.${type}` : null;
}

/** An emergency fund's target: its months times the average monthly spending, to the cent. */
export function emergencyFundTarget(
  months: number,
  averageMonthlySpending: number | null | undefined,
) {
  if (!averageMonthlySpending || averageMonthlySpending <= 0) return null;
  return Math.round(months * averageMonthlySpending * 100) / 100;
}

export function clampReserveMonths(months: number) {
  return Math.min(MAX_RESERVE_MONTHS, Math.max(MIN_RESERVE_MONTHS, months));
}
