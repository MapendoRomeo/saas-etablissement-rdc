/**
 * Tickets MFA conservés en `sessionStorage` (US-02-08, UX-AUTH-03/04).
 *
 * Deux tickets courts côté API :
 * - le ticket de défi (`mfa_ticket`, 5 minutes) émis par la connexion quand le
 *   MFA est actif : il autorise uniquement `POST /api/auth/mfa/verify` avec un
 *   code TOTP ou un code de secours ; il ne contient jamais de jeton de session ;
 * - le ticket d'enrôlement (`mfa_enrollment_ticket`, 10 minutes) émis par la
 *   connexion pour un rôle sensible sans MFA : il autorise uniquement
 *   l'enrôlement et sa confirmation, puis la session scopée est émise.
 *
 * Les deux sont limités à l'onglet courant, purgés à la bascule (préfixe
 * `saas.`) et ignorés puis effacés en cas d'expiration ou de contenu invalide.
 */

/** Clés de stockage locales ; le préfixe `saas.` les fait purger à la bascule. */
export const CLE_DEFI_MFA = "saas.mfa.challenge";
export const CLE_ENROLEMENT_MFA = "saas.mfa.enrollment";

export type DefiMfaEnAttente = {
  mfa_ticket: string;
  /** Échéance en millisecondes depuis l'époque Unix. */
  expire_le: number;
  user_id: string;
  email: string;
};

export type DonneesDefiMfa = {
  mfa_ticket: string;
  mfa_expires_in: number;
  user_id: string;
  email: string;
};

export type EnrolementMfaEnAttente = {
  mfa_enrollment_ticket: string;
  /** Échéance en millisecondes depuis l'époque Unix. */
  expire_le: number;
  user_id: string;
  email: string;
};

export type DonneesEnrolementMfa = {
  mfa_enrollment_ticket: string;
  mfa_enrollment_expires_in: number;
  user_id: string;
  email: string;
};

function stockageSession(): Storage | null {
  try {
    if (typeof window === "undefined") return null;
    return window.sessionStorage;
  } catch {
    return null;
  }
}

function estDefiValide(valeur: unknown): valeur is DefiMfaEnAttente {
  if (typeof valeur !== "object" || valeur === null) return false;
  const defi = valeur as Record<string, unknown>;
  return (
    typeof defi.mfa_ticket === "string" &&
    defi.mfa_ticket.trim() !== "" &&
    typeof defi.expire_le === "number" &&
    Number.isFinite(defi.expire_le) &&
    typeof defi.user_id === "string" &&
    typeof defi.email === "string"
  );
}

function estEnrolementValide(valeur: unknown): valeur is EnrolementMfaEnAttente {
  if (typeof valeur !== "object" || valeur === null) return false;
  const enrolement = valeur as Record<string, unknown>;
  return (
    typeof enrolement.mfa_enrollment_ticket === "string" &&
    enrolement.mfa_enrollment_ticket.trim() !== "" &&
    typeof enrolement.expire_le === "number" &&
    Number.isFinite(enrolement.expire_le) &&
    typeof enrolement.user_id === "string" &&
    typeof enrolement.email === "string"
  );
}

function lireEntree<T>(
  cle: string,
  valide: (valeur: unknown) => valeur is T & { expire_le: number },
): T | null {
  const stockage = stockageSession();
  if (!stockage) return null;
  let brut: string | null;
  try {
    brut = stockage.getItem(cle);
  } catch {
    return null;
  }
  if (!brut) return null;
  let analyse: unknown;
  try {
    analyse = JSON.parse(brut);
  } catch {
    effacerEntree(cle);
    return null;
  }
  if (!valide(analyse)) {
    effacerEntree(cle);
    return null;
  }
  if (analyse.expire_le <= Date.now()) {
    effacerEntree(cle);
    return null;
  }
  return analyse;
}

function effacerEntree(cle: string): void {
  try {
    stockageSession()?.removeItem(cle);
  } catch {
    // Ignoré : rien à effacer si le stockage est inaccessible.
  }
}

function ecrireEntree(cle: string, valeur: unknown): void {
  const stockage = stockageSession();
  if (!stockage) return;
  try {
    stockage.setItem(cle, JSON.stringify(valeur));
  } catch {
    // Stockage indisponible (navigation privée, quota) : l'écran retombera
    // sur l'expiration du ticket.
  }
}

export function enregistrerDefiMfa(donnees: DonneesDefiMfa): void {
  const valeur: DefiMfaEnAttente = {
    mfa_ticket: donnees.mfa_ticket,
    expire_le: Date.now() + donnees.mfa_expires_in * 1000,
    user_id: donnees.user_id,
    email: donnees.email,
  };
  ecrireEntree(CLE_DEFI_MFA, valeur);
}

export function lireDefiMfa(): DefiMfaEnAttente | null {
  return lireEntree(CLE_DEFI_MFA, estDefiValide);
}

export function effacerDefiMfa(): void {
  effacerEntree(CLE_DEFI_MFA);
}

export function enregistrerEnrolementMfa(donnees: DonneesEnrolementMfa): void {
  const valeur: EnrolementMfaEnAttente = {
    mfa_enrollment_ticket: donnees.mfa_enrollment_ticket,
    expire_le: Date.now() + donnees.mfa_enrollment_expires_in * 1000,
    user_id: donnees.user_id,
    email: donnees.email,
  };
  ecrireEntree(CLE_ENROLEMENT_MFA, valeur);
}

export function lireEnrolementMfa(): EnrolementMfaEnAttente | null {
  return lireEntree(CLE_ENROLEMENT_MFA, estEnrolementValide);
}

export function effacerEnrolementMfa(): void {
  effacerEntree(CLE_ENROLEMENT_MFA);
}
