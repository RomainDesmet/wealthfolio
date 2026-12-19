import { useQuery } from "@tanstack/react-query";

import { QueryKeys } from "@/lib/query-keys";

import { getTreasuryReport } from "../adapters";
import type { TreasuryReport, TreasuryRequest } from "../types";

export function useTreasuryReport(request: TreasuryRequest, enabled = true) {
  return useQuery<TreasuryReport, Error>({
    queryKey: [QueryKeys.SPENDING_TREASURY, request],
    queryFn: () => getTreasuryReport(request),
    enabled,
  });
}
