import type {
  HistoryChartMarkerTone,
  HistoryChartMarkerVariant,
} from "@/components/history-chart-marker";
import { isAssetBackedIncomeActivity, isSecuritiesTransfer } from "@/lib/activity-utils";
import { ActivityTypeNames } from "@/lib/constants";
import type {
  HistoryChartActivity,
  HistoryChartActivityMarker,
  HistoryChartData,
} from "@/components/history-chart-symbol";
import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { ActivityDetails, ActivityType } from "@/lib/types";

export type AssetActivityMarkerVariant = Exclude<HistoryChartMarkerVariant, "snapshot">;

export const ASSET_MARKER_ACTIVITY_TYPES = [
  ActivityType.BUY,
  ActivityType.SELL,
  ActivityType.SPLIT,
  ActivityType.DIVIDEND,
  ActivityType.INTEREST,
  ActivityType.TRANSFER_IN,
  ActivityType.TRANSFER_OUT,
  ActivityType.ADJUSTMENT,
] as const;

export function isAssetMarkerActivity(activity: ActivityDetails, assetId: string) {
  if (activity.assetId !== assetId) {
    return false;
  }

  switch (activity.activityType) {
    case ActivityType.BUY:
    case ActivityType.SELL:
    case ActivityType.SPLIT:
    case ActivityType.ADJUSTMENT:
      return true;
    case ActivityType.TRANSFER_IN:
    case ActivityType.TRANSFER_OUT:
      return isSecuritiesTransfer(activity.activityType, activity.assetSymbol, activity.assetId);
    case ActivityType.DIVIDEND:
    case ActivityType.INTEREST:
      return isAssetBackedIncomeActivity(
        activity.activityType,
        activity.assetSymbol,
        activity.assetId,
      );
    default:
      return false;
  }
}

export function activityMarkerVariant(activityType: ActivityType): AssetActivityMarkerVariant {
  if (activityType === ActivityType.BUY) return "buy";
  if (activityType === ActivityType.SELL) return "sell";
  if (activityType === ActivityType.SPLIT) return "split";
  return "activity";
}

export function activityMarkerLabel(activityType: ActivityType) {
  if (activityType === ActivityType.SPLIT) return "SP";
  if (activityType === ActivityType.ADJUSTMENT) return "AD";
  if (activityType === ActivityType.TAX) return "TX";
  return (ActivityTypeNames[activityType] ?? activityType).charAt(0).toUpperCase();
}

export function activityMarkerTone(activityType: ActivityType): HistoryChartMarkerTone {
  switch (activityType) {
    case ActivityType.DIVIDEND:
    case ActivityType.INTEREST:
      return "info";
    case ActivityType.BUY:
    case ActivityType.DEPOSIT:
    case ActivityType.TRANSFER_IN:
      return "success";
    case ActivityType.SELL:
    case ActivityType.WITHDRAWAL:
    case ActivityType.TRANSFER_OUT:
    case ActivityType.FEE:
    case ActivityType.TAX:
      return "destructive";
    case ActivityType.SPLIT:
      return "warning";
    case ActivityType.ADJUSTMENT:
      return "secondary";
    default:
      return "default";
  }
}

/** How far a marker may move to reach a quote: a long weekend with a holiday. */
const MAX_MARKER_SHIFT_DAYS = 5;

/** Whole days from one `yyyy-MM-dd` key to a later one. */
function daysBetween(from: string, to: string): number {
  const day = (key: string) =>
    Date.UTC(Number(key.slice(0, 4)), Number(key.slice(5, 7)) - 1, Number(key.slice(8, 10)));
  return Math.round((day(to) - day(from)) / 86_400_000);
}

export function buildChartActivityData(
  data: HistoryChartData[],
  activities: ActivityDetails[],
  timezone?: string,
): {
  chartData: HistoryChartData[];
  activityMarkers: HistoryChartActivityMarker[];
} {
  if (activities.length === 0 || data.length === 0) {
    return { chartData: data, activityMarkers: [] };
  }

  // An activity sits on its own day's quote, or on the next one when that day
  // has none (a weekend or a holiday). One with no quote within a few days
  // (before the history starts, a long gap, a manual price) gets no marker
  // rather than a misleading one.
  const pointKeys = data.map((point) => dateKey(point));
  const pointIndexFor = (key: string): number | null => {
    let low = 0;
    let high = pointKeys.length;
    while (low < high) {
      const mid = (low + high) >> 1;
      if (pointKeys[mid] < key) low = mid + 1;
      else high = mid;
    }
    if (low < pointKeys.length) {
      return daysBetween(key, pointKeys[low]) <= MAX_MARKER_SHIFT_DAYS ? low : null;
    }
    // Past the last quote (today's trade before today's close): the last one.
    const last = pointKeys.length - 1;
    return daysBetween(pointKeys[last], key) <= MAX_MARKER_SHIFT_DAYS ? last : null;
  };

  const activitiesByPoint = new Map<number, HistoryChartActivity[]>();
  for (const activity of activities) {
    const index = pointIndexFor(activityDayKey(activity, timezone));
    if (index === null) continue;
    const chartActivity: HistoryChartActivity = {
      id: activity.id,
      variant: activityMarkerVariant(activity.activityType),
      markerLabel: activityMarkerLabel(activity.activityType),
      markerTone: activityMarkerTone(activity.activityType),
      activityType: activity.activityType,
      date: activity.date,
      quantity: activity.quantity,
      unitPrice: activity.unitPrice,
      amount: activity.amount,
      fee: activity.fee,
      currency: activity.currency,
    };
    const existing = activitiesByPoint.get(index);
    if (existing) existing.push(chartActivity);
    else activitiesByPoint.set(index, [chartActivity]);
  }

  const chartData: HistoryChartData[] = [];
  const activityMarkers: HistoryChartActivityMarker[] = [];

  data.forEach((point, index) => {
    const activitiesForPoint = activitiesByPoint.get(index);

    if (!activitiesForPoint) {
      chartData.push(point);
      return;
    }

    const chartPoint = { ...point, activities: activitiesForPoint };
    chartData.push(chartPoint);
    for (const activity of activitiesForPoint) {
      activityMarkers.push({
        id: activity.id,
        point: chartPoint,
        variant: activity.variant,
        markerLabel: activity.markerLabel,
        markerTone: activity.markerTone,
      });
    }
  });

  return { chartData, activityMarkers };
}

/** A quote's calendar day, as the quote stores it. */
function dateKey(value: { timestamp: string }) {
  return value.timestamp.slice(0, 10);
}

/**
 * An activity's day in the app's time zone: an activity stored at
 * 2026-07-05T22:00Z happened on 6 July in Paris.
 */
export function activityDayKey(activity: { date?: string | Date }, timezone?: string) {
  if (!activity.date) return "";
  const date = activity.date instanceof Date ? activity.date : new Date(activity.date);
  if (Number.isNaN(date.getTime())) return "";
  return formatZonedDateKey(date, timezone);
}
