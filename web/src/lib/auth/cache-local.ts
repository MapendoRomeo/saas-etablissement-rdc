/**
 * Purge des caches locaux à la bascule ou à la déconnexion (US-02-04,
 * US-19-03, UX § 5.4, guide frontend B.11).
 *
 * Seules les clés applicatives préfixées (`saas.`, `tenant:`) sont effacées,
 * dans `localStorage` comme dans `sessionStorage` ; les données des autres
 * origines logiques ou outils ne sont jamais touchées. Le rechargement complet
 * de la page cible (`naviguerVers`) garantit ensuite que plus aucune donnée de
 * l'ancien établissement ne subsiste en mémoire.
 */

export const PREFIXES_CACHES_LOCAUX = ["saas.", "tenant:"] as const;

function purgerStockage(stockage: Storage | null): void {
  if (!stockage) return;
  const cles: string[] = [];
  for (let index = 0; index < stockage.length; index += 1) {
    const cle = stockage.key(index);
    if (
      cle &&
      PREFIXES_CACHES_LOCAUX.some((prefixe) => cle.startsWith(prefixe))
    ) {
      cles.push(cle);
    }
  }
  for (const cle of cles) {
    stockage.removeItem(cle);
  }
}

/** Purge toutes les clés applicatives locales (caches, brouillons, sélection). */
export function purgerCachesLocaux(): void {
  if (typeof window === "undefined") return;
  try {
    purgerStockage(window.localStorage);
  } catch {
    // Stockage inaccessible : rien à purger.
  }
  try {
    purgerStockage(window.sessionStorage);
  } catch {
    // Stockage inaccessible : rien à purger.
  }
}
