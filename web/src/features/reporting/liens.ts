import { pageExiste } from "@/lib/navigation/plan";

/** Page dynamique qui couvre un chemin : `/eleves/42` → `/eleves/[id]`. */
function pageDynamique(chemin: string): string {
  return chemin.replace(/\/[0-9a-f]{8}-[0-9a-f-]{27,}/gi, "/[id]");
}

/**
 * Lien proposé par l'API, ou `undefined` si l'écran n'existe pas : une ligne
 * sans destination reste un texte, jamais un lien mort.
 */
export function lienSur(href: string | null | undefined): string | undefined {
  if (!href) return undefined;
  const chemin = href.split("?")[0]!;
  return pageExiste(chemin) || pageExiste(pageDynamique(chemin))
    ? href
    : undefined;
}
