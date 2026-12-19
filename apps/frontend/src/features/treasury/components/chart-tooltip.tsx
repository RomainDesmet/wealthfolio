import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

/** The compact tooltip box the dashboard charts share. */
export function ChartTooltipBox({ children }: { children: ReactNode }) {
  return (
    <div className="bg-background/95 min-w-40 rounded-md border px-2.5 py-1.5 text-xs shadow-sm backdrop-blur-sm">
      {children}
    </div>
  );
}

export function ChartTooltipTitle({ children }: { children: ReactNode }) {
  return <div className="text-muted-foreground mb-0.5">{children}</div>;
}

/** A label and its value on one line, with an optional colour dot. */
export function ChartTooltipRow({
  label,
  value,
  color,
  strong = false,
}: {
  label: ReactNode;
  value: ReactNode;
  color?: string;
  strong?: boolean;
}) {
  return (
    <div className={cn("flex items-baseline justify-between gap-4", strong && "font-semibold")}>
      <span className="flex min-w-0 items-center gap-1.5">
        {color && (
          <span
            aria-hidden
            className="size-2 shrink-0 rounded-full"
            style={{ backgroundColor: color }}
          />
        )}
        <span className="truncate">{label}</span>
      </span>
      <span className="text-foreground shrink-0">{value}</span>
    </div>
  );
}
