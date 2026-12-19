/**
 * Navigation pleine page (US-02-04) : utilisée après une connexion, un choix
 * d'établissement ou une déconnexion afin de recharger toutes les données du
 * tenant courant et de vider tout état en mémoire.
 */
export function naviguerVers(url: string): void {
  window.location.assign(url);
}
