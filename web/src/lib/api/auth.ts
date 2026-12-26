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

import { identiteProuvee } from "@/lib/session/inactivite";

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

/** Route BFF same-origin de l'état MFA du compte connecté (US-02-08). */
export const ROUTE_BFF_MFA = "/api/auth/mfa";

/** Route BFF same-origin de démarrage d'enrôlement MFA (US-02-08). */
export const ROUTE_BFF_MFA_ENROLEMENT = "/api/auth/mfa/enroll";

/** Route BFF same-origin de confirmation d'enrôlement MFA (US-02-08). */
export const ROUTE_BFF_MFA_CONFIRMATION = "/api/auth/mfa/confirm";

/** Route BFF same-origin de vérification du second facteur (US-02-08). */
export const ROUTE_BFF_MFA_VERIFICATION = "/api/auth/mfa/verify";

/** Route BFF same-origin de renouvellement des codes de secours (US-02-08). */
export const ROUTE_BFF_MFA_CODES = "/api/auth/mfa/recovery-codes";

/** Route BFF same-origin du lien de remplacement envoyé par le support. */
export const ROUTE_BFF_MFA_REMPLACEMENT = "/api/auth/mfa/replacement";

/** Route BFF same-origin du changement de mot de passe depuis une session. */
export const ROUTE_BFF_CHANGEMENT_MOT_DE_PASSE = "/api/auth/change-password";

/** Route BFF same-origin de réauthentification (step-up) (US-02-08). */
export const ROUTE_BFF_STEP_UP = "/api/auth/step-up";

/** Établissement actif auquel l'utilisateur est rattaché. */
export type AppartenanceActive = {
  membership_id: string;
  tenant_id: string;
  tenant_name: string;
  /** Noms des rôles tenus dans cette école. */
  roles?: string[];
  is_owner?: boolean;
  /** Dernière ouverture de cette école, sur n'importe quel appareil. */
  last_opened_at?: string;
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

/** Connexion exigeant le second facteur (MFA actif) : aucun jeton de session
 * n'est émis à ce stade, seul un ticket de défi court (5 minutes) est remis. */
export type ConnexionMfaRequise = {
  mfa_required: true;
  mfa_ticket: string;
  mfa_expires_in: number;
  user_id: string;
  email: string;
};

/** Connexion d'un rôle sensible sans MFA : l'enrôlement est obligatoire avant
 * l'ouverture de session, seul un ticket d'enrôlement court (10 minutes) est
 * remis. */
export type ConnexionEnrolementMfaRequis = {
  mfa_enrollment_required: true;
  mfa_enrollment_ticket: string;
  mfa_enrollment_expires_in: number;
  user_id: string;
  email: string;
};

/** Réponse d'une connexion réussie : second facteur requis, enrôlement MFA
 * obligatoire, choix d'établissement ou session ouverte. */
export type ConnexionReussie =
  | ConnexionMfaRequise
  | ConnexionEnrolementMfaRequis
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
    ...(Array.isArray(valeur.roles)
      ? { roles: valeur.roles.filter((nom) => typeof nom === "string") }
      : {}),
    ...(valeur.is_owner === true ? { is_owner: true } : {}),
    ...(typeof valeur.last_opened_at === "string"
      ? { last_opened_at: valeur.last_opened_at }
      : {}),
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

  if (donnees.mfa_required === true) {
    if (
      typeof donnees.mfa_ticket !== "string" ||
      donnees.mfa_ticket.trim() === "" ||
      typeof donnees.mfa_expires_in !== "number" ||
      !Number.isFinite(donnees.mfa_expires_in) ||
      donnees.mfa_expires_in <= 0
    ) {
      return null;
    }
    return {
      mfa_required: true,
      mfa_ticket: donnees.mfa_ticket,
      mfa_expires_in: donnees.mfa_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
    };
  }

  if (donnees.mfa_enrollment_required === true) {
    if (
      typeof donnees.mfa_enrollment_ticket !== "string" ||
      donnees.mfa_enrollment_ticket.trim() === "" ||
      typeof donnees.mfa_enrollment_expires_in !== "number" ||
      !Number.isFinite(donnees.mfa_enrollment_expires_in) ||
      donnees.mfa_enrollment_expires_in <= 0
    ) {
      return null;
    }
    return {
      mfa_enrollment_required: true,
      mfa_enrollment_ticket: donnees.mfa_enrollment_ticket,
      mfa_enrollment_expires_in: donnees.mfa_enrollment_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
    };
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

/**
 * Réponse à une preuve d'identité (mot de passe, second facteur) : l'écran de cette
 * personne peut s'ouvrir. Une bascule d'école n'en est pas une.
 */
function connexionProuvee(corps: unknown): ConnexionReussie | null {
  const connexion = normaliserConnexion(corps);
  if (connexion && "selection_required" in connexion) {
    identiteProuvee(connexion.user_id);
  }
  return connexion;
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
    const connexion = connexionProuvee(corps);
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
    if (
      connexion &&
      "selection_required" in connexion &&
      connexion.selection_required === false
    ) {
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

export type ResultatChangementMotDePasse =
  | { ok: true; sessionsRevoked: number }
  | EchecAppel;

/**
 * Change le mot de passe du compte connecté (FR-AUTH-005). Ses autres sessions se
 * ferment, celle-ci continue. `401 STEP_UP_REQUIRED` si le compte a un second
 * facteur et qu'aucun code ne vient d'être donné.
 */
export async function changerMotDePasse(
  actuel: string,
  nouveau: string,
): Promise<ResultatChangementMotDePasse> {
  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_CHANGEMENT_MOT_DE_PASSE, {
      current_password: actuel,
      new_password: nouveau,
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  const corps = await lireCorpsJson(reponse);
  if (!reponse.ok) return resultatEchec(reponse, corps);
  const { changed, sessions_revoked: fermees } = objetJson(corps);
  return changed === true && typeof fermees === "number"
    ? { ok: true, sessionsRevoked: fermees }
    : { ok: false, code: "INTERNAL_ERROR", details: [] };
}

// ---------------------------------------------------------------------------
// Authentification multifacteur TOTP et step-up (US-02-08, UX-AUTH-03/04/09)
// ---------------------------------------------------------------------------

/** État de l'authentification multifacteur du compte connecté. */
export type EtatMfa = {
  mfa_enabled: boolean;
  mfa_required: boolean;
  recovery_codes_remaining: number;
};

/** Résultat normalisé de la lecture de l'état MFA. */
export type ResultatEtatMfa = { ok: true; donnees: EtatMfa } | EchecAppel;

/** Données d'enrôlement MFA : clé manuelle Base32 et URI `otpauth://`. */
export type EnrolementMfa = {
  manual_key: string;
  otpauth_uri: string;
  issuer: string;
  account_name: string;
};

export type ResultatEnrolementMfa =
  | { ok: true; donnees: EnrolementMfa }
  | EchecAppel;

/** Confirmation d'enrôlement : codes de secours affichés une seule fois et,
 * lorsqu'elle provient d'un ticket de connexion, session ouverte ou sélection
 * d'établissement à effectuer. */
export type ConfirmationMfa = {
  recovery_codes: string[];
  session?: ConnexionMultiEtablissements | SessionOuverte;
};

export type ResultatConfirmationMfa =
  | { ok: true; donnees: ConfirmationMfa }
  | EchecAppel;

/** Fruit de la vérification du second facteur : session ouverte ou choix
 * d'établissement (le cas échéant). */
export type SessionVerifiee = ConnexionMultiEtablissements | SessionOuverte;

export type ResultatCodesSecours = { ok: true; codes: string[] } | EchecAppel;

export type ResultatLienRemplacement =
  | { ok: true; donnees: ConnexionEnrolementMfaRequis }
  | EchecAppel;

export type ResultatVerificationMfa =
  | { ok: true; donnees: SessionVerifiee }
  | EchecAppel;

/** Moyen de réauthentification pour une action sensible (UX-AUTH-09). */
export type MoyenStepUp =
  | { password: string }
  | { code: string }
  | { recovery_code: string };

/** Résultat normalisé d'une réauthentification (step-up). */
export type ResultatStepUp = { ok: true; expires_in: number } | EchecAppel;

function objetJson(valeur: unknown): Record<string, unknown> {
  return typeof valeur === "object" && valeur !== null
    ? (valeur as Record<string, unknown>)
    : {};
}

function estSessionVerifiee(
  connexion: ConnexionReussie,
): connexion is SessionVerifiee {
  return "selection_required" in connexion;
}

async function posterJson(
  route: string,
  corps: unknown,
): Promise<Response> {
  return fetch(route, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Accept: "application/json",
    },
    body: JSON.stringify(corps),
    cache: "no-store",
    credentials: "same-origin",
  });
}

/**
 * Charge l'état MFA du compte connecté (session en cookie `HttpOnly`) :
 * MFA actif, MFA obligatoire pour le rôle et nombre de codes de secours
 * restants.
 */
export async function chargerEtatMfa(): Promise<ResultatEtatMfa> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_MFA, {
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
    const donnees = objetJson(corps);
    if (
      typeof donnees.mfa_enabled === "boolean" &&
      typeof donnees.mfa_required === "boolean" &&
      typeof donnees.recovery_codes_remaining === "number" &&
      Number.isFinite(donnees.recovery_codes_remaining) &&
      donnees.recovery_codes_remaining >= 0
    ) {
      return {
        ok: true,
        donnees: {
          mfa_enabled: donnees.mfa_enabled,
          mfa_required: donnees.mfa_required,
          recovery_codes_remaining: donnees.recovery_codes_remaining,
        },
      };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return resultatEchec(reponse, corps);
}

/**
 * Démarre l'enrôlement MFA : renvoie la clé manuelle Base32 et l'URI
 * `otpauth://` à scanner. L'identité provient du cookie de session (compte
 * connecté) ou, à la connexion d'un rôle sensible, du ticket d'enrôlement.
 * `remplacer` : le compte a déjà un second facteur, qui sert jusqu'à la
 * confirmation du nouveau. Un ticket dit lui-même s'il remplace.
 */
export async function demarrerEnrolementMfa(
  enrollmentTicket?: string,
  remplacer = false,
): Promise<ResultatEnrolementMfa> {
  const corpsRequete: Record<string, string | boolean> = {};
  if (enrollmentTicket) {
    corpsRequete.enrollment_ticket = enrollmentTicket;
  } else if (remplacer) {
    corpsRequete.replace = true;
  }

  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_MFA_ENROLEMENT, corpsRequete);
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);
  if (reponse.ok) {
    const donnees = objetJson(corps);
    if (
      typeof donnees.manual_key === "string" &&
      donnees.manual_key.trim() !== "" &&
      typeof donnees.otpauth_uri === "string" &&
      donnees.otpauth_uri.trim() !== "" &&
      typeof donnees.issuer === "string" &&
      typeof donnees.account_name === "string"
    ) {
      return {
        ok: true,
        donnees: {
          manual_key: donnees.manual_key,
          otpauth_uri: donnees.otpauth_uri,
          issuer: donnees.issuer,
          account_name: donnees.account_name,
        },
      };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return resultatEchec(reponse, corps);
}

/**
 * Confirme l'enrôlement avec un code TOTP à 6 chiffres : active le MFA,
 * renvoie les codes de secours (affichés une seule fois) et, pour un
 * enrôlement issu d'un ticket de connexion, ouvre la session ou le choix
 * d'établissement. Le code n'est jamais journalisé.
 */
export async function confirmerEnrolementMfa(
  code: string,
  enrollmentTicket?: string,
  remplacer = false,
): Promise<ResultatConfirmationMfa> {
  const corpsRequete: Record<string, string | boolean> = { code };
  if (enrollmentTicket) {
    corpsRequete.enrollment_ticket = enrollmentTicket;
  } else if (remplacer) {
    corpsRequete.replace = true;
  }

  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_MFA_CONFIRMATION, corpsRequete);
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);
  if (reponse.ok) {
    const donnees = objetJson(corps);
    if (
      donnees.enabled !== true ||
      !Array.isArray(donnees.recovery_codes) ||
      donnees.recovery_codes.length === 0 ||
      !donnees.recovery_codes.every(
        (valeur): valeur is string =>
          typeof valeur === "string" && valeur.trim() !== "",
      )
    ) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    if (typeof donnees.selection_required === "boolean") {
      const connexion = connexionProuvee(corps);
      if (!connexion || !estSessionVerifiee(connexion)) {
        return { ok: false, code: "INTERNAL_ERROR", details: [] };
      }
      return {
        ok: true,
        donnees: {
          recovery_codes: donnees.recovery_codes,
          session: connexion,
        },
      };
    }
    return {
      ok: true,
      donnees: { recovery_codes: donnees.recovery_codes },
    };
  }
  return resultatEchec(reponse, corps);
}

function estListeCodes(valeur: unknown): valeur is string[] {
  return (
    Array.isArray(valeur) &&
    valeur.length > 0 &&
    valeur.every((code) => typeof code === "string" && code.trim() !== "")
  );
}

/**
 * Crée dix nouveaux codes de secours, montrés une seule fois ; les anciens ne
 * servent plus. `401 STEP_UP_REQUIRED` sans identité confirmée par un code.
 */
export async function renouvelerCodesSecours(): Promise<ResultatCodesSecours> {
  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_MFA_CODES, {});
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  const corps = await lireCorpsJson(reponse);
  if (!reponse.ok) return resultatEchec(reponse, corps);
  const codes = objetJson(corps).recovery_codes;
  return estListeCodes(codes)
    ? { ok: true, codes }
    : { ok: false, code: "INTERNAL_ERROR", details: [] };
}

/**
 * Ouvre, avec le mot de passe, le lien envoyé par le support : rend le ticket court
 * qui permet d'activer un nouveau second facteur, sans ouvrir de session.
 */
export async function ouvrirLienRemplacement(
  token: string,
  password: string,
): Promise<ResultatLienRemplacement> {
  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_MFA_REMPLACEMENT, { token, password });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  const corps = await lireCorpsJson(reponse);
  if (!reponse.ok) return resultatEchec(reponse, corps);
  const connexion = connexionProuvee(corps);
  return connexion && "mfa_enrollment_ticket" in connexion
    ? { ok: true, donnees: connexion }
    : { ok: false, code: "INTERNAL_ERROR", details: [] };
}

/**
 * Vérifie le second facteur avec le ticket de défi (`mfa_ticket`) et soit un
 * code TOTP à 6 chiffres, soit un code de secours : ouvre la session (cookies
 * `HttpOnly` posés par le BFF) ou renvoie le ticket de sélection. Le code
 * n'est jamais journalisé.
 */
export async function verifierMfa(
  mfaTicket: string,
  facteur: { code: string } | { recovery_code: string },
): Promise<ResultatVerificationMfa> {
  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_MFA_VERIFICATION, {
      mfa_ticket: mfaTicket,
      ...facteur,
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);
  if (reponse.ok) {
    const connexion = connexionProuvee(corps);
    if (connexion && estSessionVerifiee(connexion)) {
      return { ok: true, donnees: connexion };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return resultatEchec(reponse, corps);
}

/**
 * Réauthentifie l'utilisateur pour une action sensible (step-up, UX-AUTH-09)
 * avec le mot de passe, un code TOTP ou un code de secours. Le jeton de
 * step-up est conservé côté BFF dans un cookie `HttpOnly` ; seul le succès et
 * sa durée de validité sont renvoyés au navigateur.
 */
export async function demanderStepUp(
  moyen: MoyenStepUp,
  action?: string,
): Promise<ResultatStepUp> {
  const corpsRequete: Record<string, string> = { ...moyen };
  if (action) {
    corpsRequete.action = action;
  }

  let reponse: Response;
  try {
    reponse = await posterJson(ROUTE_BFF_STEP_UP, corpsRequete);
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);
  if (reponse.ok) {
    const donnees = objetJson(corps);
    if (
      donnees.verified === true &&
      typeof donnees.expires_in === "number" &&
      Number.isFinite(donnees.expires_in) &&
      donnees.expires_in > 0
    ) {
      return { ok: true, expires_in: donnees.expires_in };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return resultatEchec(reponse, corps);
}
