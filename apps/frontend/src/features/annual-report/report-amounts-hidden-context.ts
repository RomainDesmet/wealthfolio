import { createContext } from "react";

/** Vrai quand le bilan masque les montants (mode discret, sauf impression avec montants). */
export const ReportAmountsHiddenContext = createContext(false);
