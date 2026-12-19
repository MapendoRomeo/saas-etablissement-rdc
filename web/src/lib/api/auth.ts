/**
 * Appels client du domaine authentification via le BFF Next.js (guide
 * frontend § C.5, US-02-02, US-02-03, US-02-04).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : les relais
 * same-origin `/api/auth/*` transmettent aux endpoints `/api/v1/auth/*`. Les
 * jetons de session ne transitent jamais par le JavaScript navigateur : le
 * BFF les conserve dans des cookies `HttpOnly` et retire les jetons du corps
 * JSON. Les erreurs sont traduites à partir de leur code stable ; le message
 * brut du serveur n'est jamais affiché.
 */

/** Route BFF same-origin de connexion (relais `route.ts`). */
export const ROUTE_BFF_CONNEXION = "/api/auth/login";

/** Route BFF same-origin de vérification d'e-mail (US-02-03, UX-AUTH-06). */
export const ROUTE_BFF_VERIFICATION_EMAIL = "/api/auth/verify-email";

/** Route BFF same-origin de renvoi de l'e-mail de vérification. */
export const ROUTE_BFF_RENVOI_VERIFICATION = "/api/auth/resend-verification";

/** Route BFF same-origin de demande de réinitialisation de mot de passe
 * (US-02-07, UX-AUTH-05). */
export const ROUTE_BFF_DEMANDE_REINITIALISATION =
  "/api/auth/request-password-reset";

/** Route BFF same-origin de réinitialisation effective du mot de passe. */
export const ROUTE_BFF_REINITIALISATION = "/api/auth/reset-password";

/** Route BFF same-origin de sélection / bascule d'établissement (US-02-04). */
export const ROUTE_BFF_SELECTION = "/api/auth/select-tenant";

/** Route BFF same-origin de session courante (US-02-04). */
export const ROUTE_BFF_SESSION = "/api/auth/session";

/** Route BFF same-origin de déconnexion (US-02-04). */
export const ROUTE_BFF_DECONNEXION = "/api/auth/logout";

/** Établissement actif auquel l'utilisateur est rattaché. */
export type AppartenanceActive = {
  membership_id: string;
  tenant_id: string;
  tenant_name: string;
};

/** Connexion réussie exigeant le choix d'un établissement (plusieurs
 * appartenances) : aucun jeton de session n'est émis à ce stade, seul un
 * ticket de sélection court est remis au client. */
export type ConnexionMultiEtablissements = {
  selection_required: true;
  selection_ticket: string;
  selection_expires_in: number;
  user_id: string;
  email: string;
  memberships: AppartenanceActive[];
};

/** Session ouverte pour un établissement déterminé (une seule appartenance ou
 * après sélection / bascule) : les jetons sont dans des cookies `HttpOnly`. */
export type SessionOuverte = {
  selection_required: false;
  user_id: string;
  email: string;
  tenant: AppartenanceActive;
  memberships: AppartenanceActive[];
};

/** Réponse d'une connexion réussie : choix d'établissement ou session ouverte. */
export type ConnexionReussie =
  | ConnexionMultiEtablissements
  | SessionOuverte;

/** Contexte de session courante renvoyé par `GET /api/auth/session`. */
export type SessionCourante = {
  user_id: string;
  email: string;
  tenant: AppartenanceActive;
  memberships: AppartenanceActive[];
};

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
  retryAfterSeconds?: number;
};

/** Résultat normalisé d'un appel de connexion (jamais d'exception). */
export type ResultatConnexion =
  | { ok: true; donnees: ConnexionReussie }
  | EchecAppel;

/** Résultat normalisé d'une sélection / bascule d'établissement. */
export type ResultatSelection =
  | { ok: true; donnees: SessionOuverte }
  | EchecAppel;

/** Résultat normalisé de la lecture de la session courante. */
export type ResultatSession =
  | { ok: true; donnees: SessionCourante }
  | EchecAppel;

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

function normaliserAppartenance(
  valeur: unknown,
): AppartenanceActive | null {
  if (!estAppartenance(valeur)) return null;
  return {
    membership_id: valeur.membership_id,
    tenant_id: valeur.tenant_id,
    tenant_name: valeur.tenant_name,
  };
}

function normaliserAppartenances(
  valeur: unknown,
): AppartenanceActive[] | null {
  if (!Array.isArray(valeur)) return null;
  const resultat: AppartenanceActive[] = [];
  for (const element of valeur) {
    const appartenance = normaliserAppartenance(element);
    if (!appartenance) return null;
    resultat.push(appartenance);
  }
  return resultat;
}

function normaliserConnexion(corps: unknown): ConnexionReussie | null {
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (
    typeof donnees.user_id !== "string" ||
    typeof donnees.email !== "string"
  ) {
    return null;
  }
  const memberships = normaliserAppartenances(donnees.memberships);
  if (!memberships) return null;

  if (donnees.selection_required === true) {
    if (
      typeof donnees.selection_ticket !== "string" ||
      donnees.selection_ticket.trim() === "" ||
      typeof donnees.selection_expires_in !== "number" ||
      !Number.isFinite(donnees.selection_expires_in) ||
      donnees.selection_expires_in <= 0
    ) {
      return null;
    }
    return {
      selection_required: true,
      selection_ticket: donnees.selection_ticket,
      selection_expires_in: donnees.selection_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
      memberships,
    };
  }

  if (donnees.selection_required === false) {
    const tenant = normaliserAppartenance(donnees.tenant);
    if (!tenant) return null;
    return {
      selection_required: false,
      user_id: donnees.user_id,
      email: donnees.email,
      tenant,
      memberships,
    };
  }

  return null;
}

function normaliserSessionCourante(
  corps: unknown,
): SessionCourante | null {
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (
    typeof donnees.user_id !== "string" ||
    typeof donnees.email !== "string"
  ) {
    return null;
  }
  const tenant = normaliserAppartenance(donnees.tenant);
  const memberships = normaliserAppartenances(donnees.memberships);
  if (!tenant || !memberships) return null;
  return {
    user_id: donnees.user_id,
    email: donnees.email,
    tenant,
    memberships,
  };
}

function secondesRetryAfter(reponse: Response): number | undefined {
  const brut = reponse.headers?.get("Retry-After");
  if (!brut) return undefined;
  const secondes = Number.parseInt(brut, 10);
  return Number.isFinite(secondes) && secondes > 0 ? secondes : undefined;
}

function resultatEchec(
  reponse: Response,
  corps: unknown,
): EchecAppel {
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

async function lireCorpsJson(reponse: Response): Promise<unknown> {
  try {
    return await reponse.json();
  } catch {
    return null;
  }
}

/**
 * Connecte un utilisateur : envoie `{ email, password }` au BFF et normalise
 * la réponse (choix d'établissement ou session ouverte, ou code d'erreur
 * stable). Le mot de passe n'est jamais journalisé ni conservé après succès.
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

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    const connexion = normaliserConnexion(corps);
    if (connexion) {
      return { ok: true, donnees: connexion };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}

/**
 * Choisit un établissement (phase de sélection avec `selectionTicket`) ou
 * bascule vers un autre établissement autorisé (session déjà ouverte : le BFF
 * envoie le cookie de session, aucun jeton n'est manipulé côté navigateur).
 */
export async function selectionnerEtablissement(
  tenantId: string,
  selectionTicket?: string,
): Promise<ResultatSelection> {
  const corpsRequete: Record<string, string> = { tenant_id: tenantId };
  if (selectionTicket) {
    corpsRequete.selection_ticket = selectionTicket;
  }

  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_SELECTION, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify(corpsRequete),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    const connexion = normaliserConnexion(corps);
    if (connexion && connexion.selection_required === false) {
      return { ok: true, donnees: connexion };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}

/** Charge le contexte de la session courante (vérifié côté serveur). */
export async function chargerSession(): Promise<ResultatSession> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_SESSION, {
      method: "GET",
      headers: { Accept: "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    const session = normaliserSessionCourante(corps);
    if (session) {
      return { ok: true, donnees: session };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}

/**
 * Déconnecte la session courante : le BFF tente la révocation serveur puis
 * purge les cookies `HttpOnly`. Le résultat (succès ou panne) n'empêche jamais
 * l'écran appelant de purger ses caches locaux et de revenir à la connexion.
 */
export async function deconnecter(): Promise<boolean> {
  try {
    const reponse = await fetch(ROUTE_BFF_DECONNEXION, {
      method: "POST",
      headers: { Accept: "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    });
    return reponse.ok;
  } catch {
    return false;
  }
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

  const corps = await lireCorpsJson(reponse);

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

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    return { ok: true };
  }

  return resultatEchecSimple(reponse, corps);
}

/** Résultat normalisé d'une demande de réinitialisation (jamais d'exception). */
export type ResultatDemandeReinitialisation =
  | { ok: true }
  | { ok: false; code: string; details: string[]; requestId?: string };

/** Résultat normalisé d'une réinitialisation de mot de passe. */
export type ResultatReinitialisation =
  | { ok: true }
  | { ok: false; code: string; details: string[]; requestId?: string };

function resultatEchecSimple(
  reponse: Response,
  corps: unknown,
): Extract<ResultatReinitialisation, { ok: false }> {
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
 * Demande l'envoi d'un lien de réinitialisation de mot de passe (US-02-07,
 * UX-AUTH-05). La réponse du serveur est volontairement générique (aucune
 * énumération de comptes) : tout succès HTTP significatif est normalisé en
 * `{ ok: true }`. L'adresse n'est jamais journalisée.
 */
export async function demanderReinitialisationMotDePasse(
  email: string,
): Promise<ResultatDemandeReinitialisation> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_DEMANDE_REINITIALISATION, {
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

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    return { ok: true };
  }

  return resultatEchecSimple(reponse, corps);
}

/**
 * Réinitialise le mot de passe au moyen du jeton reçu par e-mail : envoie
 * `{ token, password }` au BFF same-origin et normalise la réponse. Le jeton
 * et le mot de passe ne sont jamais journalisés ni conservés après l'appel.
 */
export async function reinitialiserMotDePasse(
  token: string,
  password: string,
): Promise<ResultatReinitialisation> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_REINITIALISATION, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ token, password }),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    const donnees =
      typeof corps === "object" && corps !== null
        ? (corps as Record<string, unknown>)
        : {};
    if (donnees.reset === true) {
      return { ok: true };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchecSimple(reponse, corps);
}
