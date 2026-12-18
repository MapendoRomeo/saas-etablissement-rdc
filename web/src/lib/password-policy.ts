/**
 * Politique de mot de passe côté client (US-02-01, UX-AUTH-07).
 *
 * Miroir des règles du module `iam` backend
 * (`backend/crates/iam/src/password.rs`) : 12 à 128 caractères, au moins une
 * lettre et un chiffre. Les messages français sont identiques à ceux renvoyés
 * par l'API (`PASSWORD_POLICY_VIOLATION.details`) ; la validation serveur
 * reste l'autorité.
 */

/** Longueur minimale d'un mot de passe (architecture § 7.2). */
export const MIN_PASSWORD_LENGTH = 12;
/** Longueur maximale acceptée. */
export const MAX_PASSWORD_LENGTH = 128;

/** Règle affichée en aide du champ, avant toute erreur. */
export const PASSWORD_RULES_HELP = `Au moins ${MIN_PASSWORD_LENGTH} caractères, avec au moins une lettre et un chiffre.`;

/** Force indicative affichée sous le champ pendant la saisie. */
export type PasswordStrength = "faible" | "moyenne" | "forte";

/** Compte les points de code Unicode (équivalent de `chars().count()` en Rust). */
function compterCaracteres(valeur: string): number {
  return Array.from(valeur).length;
}

/**
 * Valide un mot de passe et renvoie toutes les violations (messages français),
 * ou un tableau vide si le mot de passe est conforme.
 */
export function validatePassword(password: string): string[] {
  const violations: string[] = [];
  const longueur = compterCaracteres(password);

  if (longueur < MIN_PASSWORD_LENGTH) {
    violations.push(
      `Le mot de passe doit contenir au moins ${MIN_PASSWORD_LENGTH} caractères.`,
    );
  }
  if (longueur > MAX_PASSWORD_LENGTH) {
    violations.push(
      `Le mot de passe ne doit pas dépasser ${MAX_PASSWORD_LENGTH} caractères.`,
    );
  }
  if (!/\p{L}/u.test(password)) {
    violations.push("Le mot de passe doit contenir au moins une lettre.");
  }
  if (!/[0-9]/.test(password)) {
    violations.push("Le mot de passe doit contenir au moins un chiffre.");
  }

  return violations;
}

/**
 * Indique une force indicative du mot de passe (null si vide) :
 * - `faible` : politique non respectée ;
 * - `moyenne` : conforme à la politique ;
 * - `forte` : conforme, 16 caractères ou plus et au moins un symbole.
 */
export function passwordStrength(password: string): PasswordStrength | null {
  if (password.length === 0) return null;
  if (validatePassword(password).length > 0) return "faible";

  const longueur = compterCaracteres(password);
  const aUnSymbole = /[^0-9\p{L}\s]/u.test(password);
  return longueur >= 16 && aUnSymbole ? "forte" : "moyenne";
}
