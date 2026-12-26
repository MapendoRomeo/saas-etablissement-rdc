/**
 * Dernier geste d'une personne sur ce navigateur (UX § 15.2), partagé entre ses onglets.
 *
 * Le verrou n'est rien d'autre qu'un geste trop ancien : recharger la page ou en ouvrir
 * une autre ne le lève pas. La clé n'a pas le préfixe `saas.`, que la bascule d'école
 * efface : changer d'école ne prouve pas qui est devant l'écran. Seul un mot de passe
 * accepté remet le compteur à zéro. Le serveur, lui, garde la session et ses propres
 * limites : ce verrou protège un écran, pas un compte.
 */

export const DELAI_VERROU_MS = 30 * 60_000;

/** Un geste n'est réécrit qu'au bout de ce temps : une souris qui bouge n'écrit pas. */
const PAS_MS = 5_000;

const cle = (userId: string) => `inactivite:${userId}`;

/** Quand le navigateur refuse le stockage : le verrou vaut alors pour cet onglet. */
const secours = new Map<string, number>();

function dernierGeste(userId: string): number | null {
  try {
    const lu = Number(window.localStorage.getItem(cle(userId)));
    if (lu > 0) return lu;
  } catch {
    // Stockage inaccessible.
  }
  return secours.get(userId) ?? null;
}

/** Remet le compteur à zéro : la personne vient de prouver qui elle est. */
export function identiteProuvee(userId: string): void {
  const maintenant = Date.now();
  secours.set(userId, maintenant);
  try {
    window.localStorage.setItem(cle(userId), String(maintenant));
  } catch {
    // Stockage inaccessible : `secours` suffit à cet onglet.
  }
}

/** `true` si l'écran doit rester couvert. Le premier passage ouvre le compteur. */
export function estInactif(userId: string): boolean {
  const geste = dernierGeste(userId);
  if (geste === null) {
    identiteProuvee(userId);
    return false;
  }
  // Une horloge reculée d'autant ne rouvre pas l'écran : elle le couvre.
  return Math.abs(Date.now() - geste) >= DELAI_VERROU_MS;
}

/** Note un geste, sauf s'il vient trop tard ; rend `true` si l'écran doit se couvrir. */
export function noterGeste(userId: string): boolean {
  if (estInactif(userId)) return true;
  if (Date.now() - (dernierGeste(userId) ?? 0) >= PAS_MS) identiteProuvee(userId);
  return false;
}
