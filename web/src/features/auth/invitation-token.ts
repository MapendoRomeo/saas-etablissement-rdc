/**
 * Extraction du jeton d'invitation depuis les paramètres d'URL de
 * `/activation` (UX-AUTH-07). Le jeton n'est jamais affiché ni journalisé.
 */

/** Paramètres de recherche d'une page App Router (Next.js 16 : objet résolu). */
export type ParametresRecherche = Record<string, string | string[] | undefined>;

/**
 * Renvoie le jeton trimé porté par `?token=…`, ou une chaîne vide si absent,
 * multiples ou non textuel.
 */
export function extraireJetonInvitation(params: ParametresRecherche): string {
  const brut = params.token;
  return typeof brut === "string" ? brut.trim() : "";
}

/**
 * Extraction du jeton de vérification d'e-mail depuis les paramètres d'URL de
 * `/verifier-email` (UX-AUTH-06). Le jeton n'est jamais affiché ni journalisé.
 */
export function extraireJetonVerification(
  params: ParametresRecherche,
): string {
  const brut = params.token;
  return typeof brut === "string" ? brut.trim() : "";
}

/** Jeton du lien de remplacement d'un second facteur (`/mfa/remplacement`). */
export function extraireJetonRemplacement(params: ParametresRecherche): string {
  const brut = params.token;
  return typeof brut === "string" ? brut.trim() : "";
}

/**
 * Extraction du jeton de réinitialisation de mot de passe depuis les
 * paramètres d'URL de `/reinitialiser-mot-de-passe` (UX-AUTH-05). Le jeton
 * n'est jamais affiché ni journalisé.
 */
export function extraireJetonReinitialisation(
  params: ParametresRecherche,
): string {
  const brut = params.token;
  return typeof brut === "string" ? brut.trim() : "";
}
