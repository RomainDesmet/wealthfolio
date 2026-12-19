import { usePlatform } from "@/hooks/use-platform";

/**
 * L'application mobile (Tauri sur iOS ou Android) n'a pas de dialogue d'impression :
 * `window.print` n'y fait rien. Un navigateur de téléphone, lui, imprime ou partage en PDF.
 */
export function useCanPrint(): boolean {
  const { isTauri, isMobile } = usePlatform();
  return !(isTauri && isMobile);
}
