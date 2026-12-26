/**
 * Gestion serveur (BFF) des cookies de session et assainissement des réponses
 * d'authentification (US-02-04, US-02-05, FR-IAM-002, FR-AUTH-008,
 * FR-AUTH-002, architecture § 7.2).
 *
 * Le navigateur ne voit jamais les jetons d'accès ni de rafraîchissement :
 * le BFF les place dans des cookies `HttpOnly`, `SameSite=Lax` (`Secure` en
 * production) puis retire les jetons du corps JSON renvoyé au client. Le
 * jeton d'accès (`saas_access`) est envoyé à toutes les routes ; le jeton de
 * rafraîchissement (`saas_refresh`) est limité au chemin `/api`, c'est-à-dire
 * aux seuls relais serveur : le relais métier `/api/v1` doit pouvoir
 * prolonger une session dont l'accès (15 minutes) a expiré. Chaque
 * rafraîchissement fait tourner le jeton : les nouveaux cookies remplacent les
 * anciens, et un refus de l'API purge les cookies de session.
 */

export const COOKIE_ACCES = "saas_access";
export const COOKIE_REFRESH = "saas_refresh";
export const COOKIE_STEP_UP = "saas_stepup";
/** Ticket du propriétaire d'une école fermée : il n'ouvre que la copie de ses données. */
export const COOKIE_SORTIE = "saas_sortie";
export const CHEMIN_COOKIE_ACCES = "/";
export const CHEMIN_COOKIE_REFRESH = "/api";
/** Chemin employé avant le relais `/api/v1` : encore effacé à la déconnexion. */
export const ANCIEN_CHEMIN_COOKIE_REFRESH = "/api/auth";
export const CHEMIN_COOKIE_STEP_UP = "/api";
export const CHEMIN_COOKIE_SORTIE = "/api/v1/closed-schools";

export const MESSAGE_SESSION_INVALIDE =
  "Votre session n'est pas valide. Connectez-vous à nouveau.";

type ObjetJson = Record<string, unknown>;

export type AppartenanceBff = {
  membership_id: string;
  tenant_id: string;
  tenant_name: string;
  /** Noms des rôles tenus dans cette école. */
  roles?: string[];
  is_owner?: true;
  /** Dernière ouverture de cette école, sur n'importe quel appareil. */
  last_opened_at?: string;
};

export type JetonsBff = {
  access_token: string;
  refresh_token: string;
  expires_in: number;
  refresh_expires_in: number;
};

export function estCookieSecurise(): boolean {
  return process.env.NODE_ENV === "production";
}

/**
 * Lit une valeur de cookie depuis l'en-tête `Cookie` de la requête. Si le nom
 * apparaît deux fois, la dernière occurrence l'emporte : le navigateur envoie
 * d'abord le cookie au chemin le plus long, donc un éventuel `saas_refresh`
 * posé à l'ancien chemin `/api/auth`.
 */
export function lireCookie(request: Request, nom: string): string | undefined {
  const entete = request.headers.get("cookie");
  if (!entete) return undefined;
  let trouve: string | undefined;
  for (const morceau of entete.split(";")) {
    const index = morceau.indexOf("=");
    if (index === -1) continue;
    if (morceau.slice(0, index).trim() !== nom) continue;
    const valeur = morceau.slice(index + 1).trim();
    if (!valeur) continue;
    try {
      trouve = decodeURIComponent(valeur);
    } catch {
      trouve = valeur;
    }
  }
  return trouve;
}

function serialiserCookie(
  nom: string,
  valeur: string,
  maxAge: number,
  chemin: string,
): string {
  const parties = [
    `${nom}=${encodeURIComponent(valeur)}`,
    `Path=${chemin}`,
    `Max-Age=${Math.max(0, Math.floor(maxAge))}`,
    "HttpOnly",
    "SameSite=Lax",
  ];
  if (estCookieSecurise()) {
    parties.push("Secure");
  }
  return parties.join("; ");
}

/** Cookies `Set-Cookie` d'ouverture de session (access + refresh). */
export function cookiesSession(jetons: JetonsBff): string[] {
  return [
    serialiserCookie(
      COOKIE_ACCES,
      jetons.access_token,
      jetons.expires_in,
      CHEMIN_COOKIE_ACCES,
    ),
    serialiserCookie(
      COOKIE_REFRESH,
      jetons.refresh_token,
      jetons.refresh_expires_in,
      CHEMIN_COOKIE_REFRESH,
    ),
  ];
}

/**
 * Cookie `Set-Cookie` du jeton de step-up (réauthentification récente pour
 * une action sensible, US-02-08, UX-AUTH-09) : `HttpOnly`, limité au préfixe
 * `/api` (les futurs relais d'actions sensibles le convertissent en en-tête
 * `x-step-up-token` côté serveur) et à courte durée (5 minutes).
 */
export function cookieStepUp(jeton: string, expiresIn: number): string {
  return serialiserCookie(
    COOKIE_STEP_UP,
    jeton,
    expiresIn,
    CHEMIN_COOKIE_STEP_UP,
  );
}

/** Cookies `Set-Cookie` de purge de session (`Max-Age=0`, mêmes chemins). */
export function cookiesEffacement(): string[] {
  return [
    serialiserCookie(COOKIE_ACCES, "", 0, CHEMIN_COOKIE_ACCES),
    serialiserCookie(COOKIE_REFRESH, "", 0, CHEMIN_COOKIE_REFRESH),
  ];
}

/** Purge de déconnexion : couvre aussi l'ancien chemin du rafraîchissement. */
export function cookiesDeconnexion(): string[] {
  return [
    ...cookiesEffacement(),
    serialiserCookie(COOKIE_SORTIE, "", 0, CHEMIN_COOKIE_SORTIE),
    serialiserCookie(COOKIE_REFRESH, "", 0, ANCIEN_CHEMIN_COOKIE_REFRESH),
  ];
}

function entetesJson(setCookies: string[] = []): Headers {
  const entetes = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
  });
  for (const cookie of setCookies) {
    entetes.append("Set-Cookie", cookie);
  }
  return entetes;
}

export function reponseErreurBff(
  status: number,
  code: string,
  message: string,
  details: string[] = [],
): Response {
  return new Response(
    JSON.stringify({
      code,
      message,
      details,
      request_id: null,
      trace_id: null,
    }),
    { status, headers: entetesJson() },
  );
}

/**
 * Réponse `401 SESSION_INVALID` générique qui purge en plus les cookies
 * `HttpOnly` de session : utilisée lorsque le rafraîchissement est refusé ou
 * impossible (jeton consommé, famille révoquée, compte désactivé).
 */
export function reponseSessionInvalideAvecPurge(): Response {
  return new Response(
    JSON.stringify({
      code: "SESSION_INVALID",
      message: MESSAGE_SESSION_INVALIDE,
      details: [],
      request_id: null,
      trace_id: null,
    }),
    { status: 401, headers: entetesJson(cookiesEffacement()) },
  );
}

export function reponseJson(
  status: number,
  corps: unknown,
  setCookies: string[] = [],
): Response {
  return new Response(JSON.stringify(corps), {
    status,
    headers: entetesJson(setCookies),
  });
}

export function reponseIndisponible(): Response {
  return reponseErreurBff(
    502,
    "INTERNAL_ERROR",
    "Le service d'authentification est momentanément indisponible.",
  );
}

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estNombrePositif(valeur: unknown): valeur is number {
  return (
    typeof valeur === "number" && Number.isFinite(valeur) && valeur > 0
  );
}

export function assainirAppartenance(valeur: unknown): AppartenanceBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as ObjetJson;
  if (
    !estTexteNonVide(objet.membership_id) ||
    !estTexteNonVide(objet.tenant_id) ||
    !estTexteNonVide(objet.tenant_name)
  ) {
    return null;
  }
  return {
    membership_id: objet.membership_id,
    tenant_id: objet.tenant_id,
    tenant_name: objet.tenant_name,
    // Ce que montre le choix de l'école (UX-AUTH-02).
    ...(Array.isArray(objet.roles) && objet.roles.every(estTexteNonVide)
      ? { roles: objet.roles }
      : {}),
    ...(objet.is_owner === true ? { is_owner: true } : {}),
    ...(estTexteNonVide(objet.last_opened_at)
      ? { last_opened_at: objet.last_opened_at }
      : {}),
  };
}

function assainirAppartenances(
  valeur: unknown,
): AppartenanceBff[] | null {
  if (!Array.isArray(valeur)) return null;
  const resultat: AppartenanceBff[] = [];
  for (const element of valeur) {
    const appartenance = assainirAppartenance(element);
    if (!appartenance) return null;
    resultat.push(appartenance);
  }
  return resultat;
}

export function relayerErreurApi(
  statusApi: number,
  texteApi: string,
  retryAfter?: string | null,
): Response {
  const entetes = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
  });
  if (retryAfter) {
    entetes.set("Retry-After", retryAfter);
  }
  return new Response(texteApi, { status: statusApi, headers: entetes });
}

function avecCookies(reponse: Response, setCookies: string[]): Response {
  for (const cookie of setCookies) {
    reponse.headers.append("Set-Cookie", cookie);
  }
  return reponse;
}

function analyserReponse(
  texteApi: string,
  statusApi: number,
  retryAfter?: string | null,
): { donnees: ObjetJson } | { reponse: Response } {
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return { reponse: reponseIndisponible() };
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return { reponse: reponseIndisponible() };
  }
  if (statusApi !== 200) {
    return { reponse: relayerErreurApi(statusApi, texteApi, retryAfter) };
  }
  return { donnees: corps as ObjetJson };
}

/**
 * École suspendue ou archivée : l'API refuse la connexion (`403 TENANT_INACTIVE`), et ce
 * refus remet à son seul propriétaire un ticket pour en reprendre les données. Le ticket
 * passe dans un cookie `HttpOnly` limité à ces routes ; le navigateur n'apprend que son
 * existence, par un code à part. Cette personne n'a aucune session : celle qui resterait
 * dans le navigateur, d'un autre compte ou d'avant la fermeture, s'efface.
 */
function traiterSortie(texteApi: string, statusApi: number): Response | null {
  if (statusApi !== 403) return null;
  let corps: ObjetJson;
  try {
    corps = JSON.parse(texteApi) as ObjetJson;
  } catch {
    return null;
  }
  const donnees = corps?.data as ObjetJson | undefined;
  const sortie = donnees?.school_exit as ObjetJson | undefined;
  if (
    !sortie ||
    !estTexteNonVide(sortie.ticket) ||
    !estNombrePositif(sortie.expires_in)
  ) {
    return null;
  }
  return reponseJson(
    403,
    {
      code: "SCHOOL_CLOSED_OWNER",
      message: corps.message,
      details: [],
      request_id: corps.request_id ?? null,
      trace_id: corps.trace_id ?? null,
    },
    [
      ...cookiesEffacement(),
      serialiserCookie(
        COOKIE_SORTIE,
        sortie.ticket,
        sortie.expires_in,
        CHEMIN_COOKIE_SORTIE,
      ),
    ],
  );
}

/**
 * Traite une réponse de `POST /api/v1/auth/login`,
 * `POST /api/v1/auth/select-tenant`, `POST /api/v1/auth/switch-tenant` ou
 * `POST /api/v1/auth/mfa/verify` :
 * - `mfa_required: true` → relais assaini du ticket de défi MFA court
 *   (aucun jeton de session, US-02-08) ;
 * - `mfa_enrollment_required: true` → relais assaini du ticket d'enrôlement
 *   MFA court (rôle sensible sans MFA, US-02-08) ;
 * - `selection_required: true` → relais assaini du ticket de sélection court ;
 * - `selection_required: false` → pose des cookies `HttpOnly` et renvoie un
 *   corps sans aucun jeton ;
 * - école fermée, compte propriétaire → [`traiterSortie`] ;
 * - erreur API → relais du JSON d'erreur stable ;
 * - réponse inattendue ou non JSON → `502` générique.
 */
export function traiterReponseAuthentification(
  texteApi: string,
  statusApi: number,
  retryAfter?: string | null,
): Response {
  const sortie = traiterSortie(texteApi, statusApi);
  if (sortie) return sortie;
  const analyse = analyserReponse(texteApi, statusApi, retryAfter);
  if ("reponse" in analyse) return analyse.reponse;
  const donnees = analyse.donnees;

  if (donnees.mfa_required === true) {
    if (
      !estTexteNonVide(donnees.mfa_ticket) ||
      !estNombrePositif(donnees.mfa_expires_in) ||
      !estTexteNonVide(donnees.user_id) ||
      !estTexteNonVide(donnees.email)
    ) {
      return reponseIndisponible();
    }
    return reponseJson(200, {
      mfa_required: true,
      mfa_ticket: donnees.mfa_ticket,
      mfa_expires_in: donnees.mfa_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
    });
  }

  if (donnees.mfa_enrollment_required === true) {
    if (
      !estTexteNonVide(donnees.mfa_enrollment_ticket) ||
      !estNombrePositif(donnees.mfa_enrollment_expires_in) ||
      !estTexteNonVide(donnees.user_id) ||
      !estTexteNonVide(donnees.email)
    ) {
      return reponseIndisponible();
    }
    return reponseJson(200, {
      mfa_enrollment_required: true,
      mfa_enrollment_ticket: donnees.mfa_enrollment_ticket,
      mfa_enrollment_expires_in: donnees.mfa_enrollment_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
    });
  }

  if (
    !estTexteNonVide(donnees.user_id) ||
    !estTexteNonVide(donnees.email)
  ) {
    return reponseIndisponible();
  }
  const memberships = assainirAppartenances(donnees.memberships);
  if (!memberships) return reponseIndisponible();

  if (donnees.selection_required === true) {
    if (
      !estTexteNonVide(donnees.selection_ticket) ||
      !estNombrePositif(donnees.selection_expires_in)
    ) {
      return reponseIndisponible();
    }
    return reponseJson(200, {
      selection_required: true,
      selection_ticket: donnees.selection_ticket,
      selection_expires_in: donnees.selection_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
      memberships,
    });
  }

  if (donnees.selection_required === false) {
    if (
      !estTexteNonVide(donnees.access_token) ||
      !estTexteNonVide(donnees.refresh_token) ||
      !estNombrePositif(donnees.expires_in) ||
      !estNombrePositif(donnees.refresh_expires_in)
    ) {
      return reponseIndisponible();
    }
    const tenant = assainirAppartenance(donnees.tenant);
    if (!tenant) return reponseIndisponible();
    const cookies = cookiesSession({
      access_token: donnees.access_token,
      refresh_token: donnees.refresh_token,
      expires_in: donnees.expires_in,
      refresh_expires_in: donnees.refresh_expires_in,
    });
    return reponseJson(
      200,
      {
        selection_required: false,
        user_id: donnees.user_id,
        email: donnees.email,
        tenant,
        memberships,
      },
      cookies,
    );
  }

  return reponseIndisponible();
}

/**
 * Traite la réponse de `GET /api/v1/auth/session` : ne renvoie que le
 * contexte public assaini (jamais de jeton ni de champ inattendu). Les
 * `setCookies` éventuels (jetons rotatifs issus d'un rafraîchissement
 * transparent) sont joints à toutes les réponses, y compris en erreur.
 */
export function traiterReponseSessionCourante(
  texteApi: string,
  statusApi: number,
  setCookies: string[] = [],
): Response {
  const analyse = analyserReponse(texteApi, statusApi);
  if ("reponse" in analyse) return avecCookies(analyse.reponse, setCookies);
  const donnees = analyse.donnees;

  if (
    !estTexteNonVide(donnees.user_id) ||
    !estTexteNonVide(donnees.email)
  ) {
    return avecCookies(reponseIndisponible(), setCookies);
  }
  const tenant = assainirAppartenance(donnees.tenant);
  const memberships = assainirAppartenances(donnees.memberships);
  if (!tenant || !memberships) {
    return avecCookies(reponseIndisponible(), setCookies);
  }

  return reponseJson(
    200,
    {
      user_id: donnees.user_id,
      email: donnees.email,
      tenant,
      memberships,
    },
    setCookies,
  );
}

/**
 * Traite la réponse de `GET /api/v1/auth/mfa` : relais assaini de l'état MFA
 * du compte connecté (jamais de champ inattendu).
 */
export function traiterReponseEtatMfa(
  texteApi: string,
  statusApi: number,
): Response {
  const analyse = analyserReponse(texteApi, statusApi);
  if ("reponse" in analyse) return analyse.reponse;
  const donnees = analyse.donnees;
  if (
    typeof donnees.mfa_enabled !== "boolean" ||
    typeof donnees.mfa_required !== "boolean" ||
    typeof donnees.recovery_codes_remaining !== "number" ||
    !Number.isFinite(donnees.recovery_codes_remaining) ||
    donnees.recovery_codes_remaining < 0
  ) {
    return reponseIndisponible();
  }
  return reponseJson(200, {
    mfa_enabled: donnees.mfa_enabled,
    mfa_required: donnees.mfa_required,
    recovery_codes_remaining: donnees.recovery_codes_remaining,
  });
}

/**
 * Traite la réponse de `POST /api/v1/auth/mfa/enroll` : relais assaini de la
 * clé manuelle et de l'URI `otpauth://` (jamais d'autre champ).
 */
export function traiterReponseEnrolementMfa(
  texteApi: string,
  statusApi: number,
): Response {
  const analyse = analyserReponse(texteApi, statusApi);
  if ("reponse" in analyse) return analyse.reponse;
  const donnees = analyse.donnees;
  if (
    !estTexteNonVide(donnees.manual_key) ||
    !estTexteNonVide(donnees.otpauth_uri) ||
    !estTexteNonVide(donnees.issuer) ||
    !estTexteNonVide(donnees.account_name)
  ) {
    return reponseIndisponible();
  }
  return reponseJson(200, {
    manual_key: donnees.manual_key,
    otpauth_uri: donnees.otpauth_uri,
    issuer: donnees.issuer,
    account_name: donnees.account_name,
  });
}

function assainirCodesSecours(valeur: unknown): string[] | null {
  if (!Array.isArray(valeur) || valeur.length === 0) return null;
  const codes: string[] = [];
  for (const element of valeur) {
    if (!estTexteNonVide(element)) return null;
    codes.push(element);
  }
  return codes;
}

/**
 * Traite la réponse de `POST /api/v1/auth/mfa/recovery-codes` : les dix codes,
 * rien d'autre.
 */
export function traiterReponseCodesSecours(
  texteApi: string,
  statusApi: number,
): Response {
  const analyse = analyserReponse(texteApi, statusApi);
  if ("reponse" in analyse) return analyse.reponse;
  const codes = assainirCodesSecours(analyse.donnees.recovery_codes);
  return codes
    ? reponseJson(200, { recovery_codes: codes })
    : reponseIndisponible();
}

/** Traite `POST /api/v1/auth/change-password` : combien de sessions il a fermées. */
export function traiterReponseChangementMotDePasse(
  texteApi: string,
  statusApi: number,
  retryAfter?: string | null,
): Response {
  const analyse = analyserReponse(texteApi, statusApi, retryAfter);
  if ("reponse" in analyse) return analyse.reponse;
  const { changed, sessions_revoked: fermees } = analyse.donnees;
  return changed === true && typeof fermees === "number"
    ? reponseJson(200, { changed: true, sessions_revoked: fermees })
    : reponseIndisponible();
}

/**
 * Traite la réponse de `POST /api/v1/auth/mfa/confirm` :
 * - `selection_required: true` → codes de secours + ticket de sélection court ;
 * - `selection_required: false` → codes de secours, pose des cookies
 *   `HttpOnly` de session et renvoie un corps sans aucun jeton ;
 * - `selection_required` absent (confirmation par session) → codes de secours ;
 * - erreur API → relais du JSON d'erreur stable ;
 * - réponse inattendue ou non JSON → `502` générique.
 */
export function traiterReponseConfirmationMfa(
  texteApi: string,
  statusApi: number,
  retryAfter?: string | null,
): Response {
  const analyse = analyserReponse(texteApi, statusApi, retryAfter);
  if ("reponse" in analyse) return analyse.reponse;
  const donnees = analyse.donnees;

  if (donnees.enabled !== true) return reponseIndisponible();
  const recoveryCodes = assainirCodesSecours(donnees.recovery_codes);
  if (!recoveryCodes) return reponseIndisponible();

  if (donnees.selection_required === undefined) {
    return reponseJson(200, { enabled: true, recovery_codes: recoveryCodes });
  }

  if (
    !estTexteNonVide(donnees.user_id) ||
    !estTexteNonVide(donnees.email)
  ) {
    return reponseIndisponible();
  }
  const memberships = assainirAppartenances(donnees.memberships);
  if (!memberships) return reponseIndisponible();

  if (donnees.selection_required === true) {
    if (
      !estTexteNonVide(donnees.selection_ticket) ||
      !estNombrePositif(donnees.selection_expires_in)
    ) {
      return reponseIndisponible();
    }
    return reponseJson(200, {
      enabled: true,
      recovery_codes: recoveryCodes,
      selection_required: true,
      selection_ticket: donnees.selection_ticket,
      selection_expires_in: donnees.selection_expires_in,
      user_id: donnees.user_id,
      email: donnees.email,
      memberships,
    });
  }

  if (donnees.selection_required === false) {
    if (
      !estTexteNonVide(donnees.access_token) ||
      !estTexteNonVide(donnees.refresh_token) ||
      !estNombrePositif(donnees.expires_in) ||
      !estNombrePositif(donnees.refresh_expires_in)
    ) {
      return reponseIndisponible();
    }
    const tenant = assainirAppartenance(donnees.tenant);
    if (!tenant) return reponseIndisponible();
    const cookies = cookiesSession({
      access_token: donnees.access_token,
      refresh_token: donnees.refresh_token,
      expires_in: donnees.expires_in,
      refresh_expires_in: donnees.refresh_expires_in,
    });
    return reponseJson(
      200,
      {
        enabled: true,
        recovery_codes: recoveryCodes,
        selection_required: false,
        user_id: donnees.user_id,
        email: donnees.email,
        tenant,
        memberships,
      },
      cookies,
    );
  }

  return reponseIndisponible();
}

/**
 * Traite la réponse de `POST /api/v1/auth/step-up` : le jeton de step-up à
 * courte durée est posé dans un cookie `HttpOnly` (`saas_stepup`, chemin
 * `/api`) et retiré du corps ; le navigateur n'en voit jamais la valeur.
 */
export function traiterReponseStepUp(
  texteApi: string,
  statusApi: number,
  retryAfter?: string | null,
): Response {
  const analyse = analyserReponse(texteApi, statusApi, retryAfter);
  if ("reponse" in analyse) return analyse.reponse;
  const donnees = analyse.donnees;
  if (
    !estTexteNonVide(donnees.step_up_token) ||
    !estNombrePositif(donnees.expires_in)
  ) {
    return reponseIndisponible();
  }
  return reponseJson(
    200,
    { verified: true, expires_in: donnees.expires_in },
    [cookieStepUp(donnees.step_up_token, donnees.expires_in)],
  );
}
