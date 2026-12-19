// La route du bilan, hors de la coquille de l'application : elle reprend ce que la
// coquille fait pour ses pages (renvoi vers l'accueil tant que l'accueil n'est pas fini,
// écoute des événements du serveur, filet d'erreur), sans la navigation.
import { lazy, Suspense } from "react";
import { Navigate } from "react-router-dom";

import { useSettingsContext } from "@/lib/settings-provider";
import { PageErrorBoundary } from "@/pages/layouts/page-error-boundary";
import useGlobalEventListener from "@/use-global-event-listener";

// Le bilan se charge à part : il n'est utile qu'une fois par an.
const AnnualReportPage = lazy(() => import("./annual-report-page"));

export function AnnualReportRoute() {
  const { settings } = useSettingsContext();
  useGlobalEventListener();
  if (!settings?.onboardingCompleted) return <Navigate to="/onboarding" />;
  return (
    <PageErrorBoundary>
      <Suspense fallback={null}>
        <AnnualReportPage />
      </Suspense>
    </PageErrorBoundary>
  );
}
