/**
 * Validation d'adresse e-mail côté client (US-02-02, UX-AUTH-01).
 *
 * Miroir de `normalize_email` du module `iam` backend
 * (`backend/crates/iam/src/invitation.rs`) : espaces retirés, minuscules,
 * une seule `@`, parties non vides, un point dans le domaine, 254 caractères
 * maximum. Les messages français sont identiques à ceux de l'API ; la
 * validation serveur reste l'autorité.
 */

/** Longueur maximale d'une adresse e-mail. */
export const EMAIL_MAX_LENGTH = 254;

/** Normalise une adresse e-mail (espaces retirés, minuscules). */
export function normaliserEmail(email: string): string {
  return email.trim().toLowerCase();
}

/**
 * Valide une adresse e-mail et renvoie un message d'erreur français, ou
 * `null` si elle est valide.
 */
export function validateEmail(email: string): string | null {
  const normalisee = normaliserEmail(email);
  if (normalisee === "") {
    return "L'adresse e-mail est obligatoire.";
  }
  if (Array.from(normalisee).length > EMAIL_MAX_LENGTH) {
    return `L'adresse e-mail est trop longue (${EMAIL_MAX_LENGTH} caractères maximum).`;
  }

  const parties = normalisee.split("@");
  if (parties.length !== 2) {
    return "L'adresse e-mail n'est pas valide.";
  }
  const [local, domaine] = parties;
  const localValide =
    local !== "" &&
    !local.startsWith(".") &&
    !local.endsWith(".") &&
    !local.includes("..") &&
    !/\s/.test(local);
  const domaineValide =
    domaine.length >= 3 &&
    domaine.includes(".") &&
    !domaine.startsWith(".") &&
    !domaine.endsWith(".") &&
    !domaine.includes("..") &&
    !/\s/.test(domaine);

  return localValide && domaineValide
    ? null
    : "L'adresse e-mail n'est pas valide.";
}
