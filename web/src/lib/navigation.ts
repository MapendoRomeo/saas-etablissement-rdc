/** Navigation pleine page et retour à l'écran demandé après connexion. */

export const PARAMETRE_RETOUR = "retour";

const ACCUEIL = "/espace";

/** Étapes d'une connexion : elles se transmettent l'écran demandé. */
const ETAPES_CONNEXION = ["/connexion", "/mfa/configuration"];

/** Écrans vers lesquels revenir n'aurait pas de sens. */
const RETOURS_EXCLUS = [...ETAPES_CONNEXION, "/api", "/activation"];

function estSous(chemin: string, racines: readonly string[]): boolean {
  return racines.some(
    (racine) => chemin === racine || chemin.startsWith(`${racine}/`),
  );
}

/**
 * Chemin interne sûr, ou `null`. Un `retour` vient de l'URL : sans ce filtre,
 * `?retour=//exemple.net` enverrait l'utilisateur ailleurs après connexion.
 */
export function retourSur(valeur: string | null | undefined): string | null {
  if (!valeur || !/^\/(?![/\\])/.test(valeur)) return null;
  const base = "http://interne.invalid";
  let url: URL;
  try {
    url = new URL(valeur, base);
  } catch {
    return null;
  }
  if (url.origin !== base || url.pathname === "/") return null;
  return estSous(url.pathname, RETOURS_EXCLUS)
    ? null
    : `${url.pathname}${url.search}`;
}

/** Adresse de connexion qui ramènera à l'écran courant. */
export function urlConnexion(
  depuis: string = `${window.location.pathname}${window.location.search}`,
): string {
  const retour = retourSur(depuis);
  return retour
    ? `/connexion?${PARAMETRE_RETOUR}=${encodeURIComponent(retour)}`
    : "/connexion";
}

/**
 * Pendant une connexion, remplace l'accueil par l'écran demandé (`?retour=`) et
 * transmet cette demande d'une étape à l'autre (second facteur, choix de
 * l'établissement). Ailleurs, rend `url` inchangée.
 */
export function suivreRetour(
  url: string,
  depuis: { pathname: string; search: string },
): string {
  if (!estSous(depuis.pathname, ETAPES_CONNEXION)) return url;
  const retour = retourSur(
    new URLSearchParams(depuis.search).get(PARAMETRE_RETOUR),
  );
  if (!retour) return url;
  if (url === ACCUEIL) return retour;
  return estSous(url, ETAPES_CONNEXION)
    ? `${url}?${PARAMETRE_RETOUR}=${encodeURIComponent(retour)}`
    : url;
}

/**
 * Navigation pleine page (US-02-04) : utilisée après une connexion, un choix
 * d'établissement ou une déconnexion afin de recharger toutes les données du
 * tenant courant et de vider tout état en mémoire.
 */
export function naviguerVers(url: string): void {
  window.location.assign(suivreRetour(url, window.location));
}
