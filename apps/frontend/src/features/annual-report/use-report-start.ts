// Le début de l'histoire du patrimoine : la date de la toute première opération, lue par
// la recherche des opérations (une ligne, triée de la plus ancienne). Elle borne les
// années du bilan. Pas la date de cotation la plus ancienne des titres détenus
// (`oldestValuationDate`) : un portefeuille bien coté la ramène à hier.
import { useQuery } from "@tanstack/react-query";

import { searchActivities } from "@/adapters";

const FIRST_ACTIVITY_KEY = ["annual-report", "first-activity"] as const;
const OLDEST_FIRST = { id: "date", desc: false };

/** `YYYY-MM-DD` de la première opération, `null` s'il n'y en a aucune. */
export async function fetchFirstActivityDate(): Promise<string | null> {
  const page = await searchActivities(0, 1, {}, "", OLDEST_FIRST);
  // Typée `Date`, la date arrive en texte ISO du serveur.
  const raw: unknown = page.data[0]?.date;
  if (typeof raw === "string" && /^\d{4}-\d{2}-\d{2}/.test(raw)) return raw.slice(0, 10);
  if (raw instanceof Date && !Number.isNaN(raw.getTime())) return raw.toISOString().slice(0, 10);
  return null;
}

export function useReportStart() {
  const query = useQuery({
    queryKey: FIRST_ACTIVITY_KEY,
    queryFn: fetchFirstActivityDate,
    staleTime: 5 * 60_000,
  });
  return {
    startDate: query.data ?? null,
    // Une erreur ne bloque pas le bilan : les années remontent alors dix ans.
    isLoading: query.isLoading,
  };
}
