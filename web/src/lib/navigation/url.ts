/**
 * Change les paramètres de l'adresse sans interroger le serveur : ces écrans
 * lisent leur état dans l'URL côté navigateur, et `router.replace` relancerait
 * une requête de page à chaque onglet, filtre ou lettre saisie. Next garde
 * `useSearchParams` synchronisé avec l'historique natif.
 */
export function remplacerParametres(
  changements: Readonly<Record<string, string | null>>,
  options: { conserver?: readonly string[] } = {},
): void {
  const url = new URL(window.location.href);
  if (options.conserver) {
    for (const cle of new Set(url.searchParams.keys())) {
      if (!options.conserver.includes(cle)) url.searchParams.delete(cle);
    }
  }
  for (const [cle, valeur] of Object.entries(changements)) {
    if (valeur) url.searchParams.set(cle, valeur);
    else url.searchParams.delete(cle);
  }
  window.history.replaceState(null, "", url);
}
