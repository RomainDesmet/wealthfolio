import type { ReactNode } from "react";

import { ReportAmountsHiddenContext } from "./report-amounts-hidden-context";

export function ReportAmountsHiddenProvider({
  hidden,
  children,
}: {
  hidden: boolean;
  children: ReactNode;
}) {
  return (
    <ReportAmountsHiddenContext.Provider value={hidden}>
      {children}
    </ReportAmountsHiddenContext.Provider>
  );
}
