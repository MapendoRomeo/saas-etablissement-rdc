/**
 * Appels client du domaine authentification via le BFF Next.js (guide
 * frontend § C.5).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : le relais
 * same-origin `/api/auth/login` transmet au backend `POST /api/v1/auth/login`.
 * Les erreurs sont traduites à partir de leur code stable ; le message brut
 * du serveur n'est jamais affiché.
 */

/** Route BFF same-origin de connexion (relais `route.ts`). */
export const ROUTE_BFF_CONNEXION = "/api/auth/login";

/** Route BFF same-origin de vérification d'e-mail (US-02-03, UX-AUTH-06). */
export const ROUTE_BFF_VERIFICATION_EMAIL = "/api/auth/verify-email";

/** Route BFF same-origin de renvoi de l'e-mail de vérification. */
export const ROUTE_BFF_RENVOI_VERIFICATION = "/api/auth/resend-verification";

/** Établissement actif auquel l'utilisateur est rattaché. */
export type AppartenanceActive = {
  membership_id: string;
  tenant_id: string;
  tenant_name: string;
};

/** Réponse de l'API lors d'une connexion réussie (sans jeton à ce stade). */
export type ConnexionReussie = {
  user_id: string;
  email: string;
  memberships: AppartenanceActive[];
};

/** Résultat normalisé d'un appel de connexion (jamais d'exception). */
export type ResultatConnexion =
  | { ok: true; donnees: ConnexionReussie }
  | {
      ok: false;
      code: string;
      details: string[];
      requestId?: string;
      retryAfterSeconds?: number;
    };

function texteOuIndefini(valeur: unknown): string | undefined {
  return typeof valeur === "string" && valeur.trim() !== ""
    ? valeur
    : undefined;
}

function detailsTexte(valeur: unknown): string[] {
  return Array.isArray(valeur)
    ? valeur.filter((element): element is string => typeof element === "string")
    : [];
}

function estAppartenance(valeur: unknown): valeur is AppartenanceActive {
  if (typeof valeur !== "object" || valeur === null) return false;
  const appartenance = valeur as Record<string, unknown>;
  return (
    typeof appartenance.membership_id === "string" &&
    typeof appartenance.tenant_id === "string" &&
    typeof appartenance.tenant_name === "string"
  );
}

function estConnexionReussie(corps: unknown): corps is ConnexionReussie {
  if (typeof corps !== "object" || corps === null) return false;
  const donnees = corps as Record<string, unknown>;
  return (
    typeof donnees.user_id === "string" &&
    typeof donnees.email === "string" &&
    Array.isArray(donnees.memberships) &&
    donnees.memberships.every(estAppartenance)
  );
}

function secondesRetryAfter(reponse: Response): number | undefined {
  const brut = reponse.headers?.get("Retry-After");
  if (!brut) return undefined;
  const secondes = Number.parseInt(brut, 10);
  return Number.isFinite(secondes) && secondes > 0 ? secondes : undefined;
}

/**
 * Connecte un utilisateur : envoie `{ email, password }` au BFF et normalise
 * la réponse (succès typé ou code d'erreur stable). Le mot de passe n'est
 * jamais journalisé ni conservé après succès.
 */
export async function connecter(
  email: string,
  password: string,
): Promise<ResultatConnexion> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_CONNEXION, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ email, password }),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  let corps: unknown = null;
  try {
    corps = await reponse.json();
  } catch {
    corps = null;
  }

  if (reponse.ok) {
    if (estConnexionReussie(corps)) {
      return {
        ok: true,
        donnees: {
          user_id: corps.user_id,
          email: corps.email,
          memberships: corps.memberships.map((appartenance) => ({
            membership_id: appartenance.membership_id,
            tenant_id: appartenance.tenant_id,
            tenant_name: appartenance.tenant_name,
          })),
        },
      };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  const erreur =
    typeof corps === "object" && corps !== null
      ? (corps as Record<string, unknown>)
      : {};
  const code =
    texteOuIndefini(erreur.code) ??
    (reponse.status >= 500 ? "INTERNAL_ERROR" : "UNKNOWN_ERROR");

  return {
    ok: false,
    code,
    details: detailsTexte(erreur.details),
    requestId: texteOuIndefini(erreur.request_id),
    retryAfterSeconds: secondesRetryAfter(reponse),
  };
}

/** Résultat normalisé d'une vérification d'e-mail (jamais d'exception). */
export type ResultatVerificationEmail =
  | { ok: true }
  | { ok: false; code: string; details: string[]; requestId?: string };

/** Résultat normalisé d'une demande de renvoi (jamais d'exception). */
export type ResultatRenvoiVerification =
  | { ok: true }
  | { ok: false; code: string; details: string[]; requestId?: string };

/**
 * Vérifie une adresse e-mail au moyen du jeton reçu par e-mail : envoie
 * `{ token }` au BFF et normalise la réponse. Le jeton n'est jamais journalisé
 * ni conservé après l'appel.
 */
export async function verifierEmail(
  token: string,
): Promise<ResultatVerificationEmail> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_VERIFICATION_EMAIL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ token }),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  let corps: unknown = null;
  try {
    corps = await reponse.json();
  } catch {
    corps = null;
  }

  if (reponse.ok) {
    const donnees =
      typeof corps === "object" && corps !== null
        ? (corps as Record<string, unknown>)
        : {};
    if (donnees.verified === true) {
      return { ok: true };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  const erreur =
    typeof corps === "object" && corps !== null
      ? (corps as Record<string, unknown>)
      : {};
  const code =
    texteOuIndefini(erreur.code) ??
    (reponse.status >= 500 ? "INTERNAL_ERROR" : "UNKNOWN_ERROR");

  return {
    ok: false,
    code,
    details: detailsTexte(erreur.details),
    requestId: texteOuIndefini(erreur.request_id),
  };
}

/**
 * Demande le renvoi de l'e-mail de vérification pour une adresse e-mail.
 * La réponse du serveur est volontairement générique (aucune énumération de
 * comptes) : tout succès HTTP significatif est normalisé en `{ ok: true }`.
 */
export async function renvoyerVerificationEmail(
  email: string,
): Promise<ResultatRenvoiVerification> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_RENVOI_VERIFICATION, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ email }),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  let corps: unknown = null;
  try {
    corps = await reponse.json();
  } catch {
    corps = null;
  }

  if (reponse.ok) {
    return { ok: true };
  }

  const erreur =
    typeof corps === "object" && corps !== null
      ? (corps as Record<string, unknown>)
      : {};
  const code =
    texteOuIndefini(erreur.code) ??
    (reponse.status >= 500 ? "INTERNAL_ERROR" : "UNKNOWN_ERROR");

  return {
    ok: false,
    code,
    details: detailsTexte(erreur.details),
    requestId: texteOuIndefini(erreur.request_id),
  };
}
