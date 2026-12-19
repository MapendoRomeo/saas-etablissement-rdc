/**
 * BFF — assainissement des réponses de gestion des sessions et appareils
 * (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * Le navigateur ne reçoit que les champs nécessaires à l'écran
 * `/compte/sessions` : jamais de jeton, de hachage ni de champ inattendu. Une
 * réponse `401` de l'API est traduite en `401 SESSION_INVALID` générique avec
 * purge des cookies `HttpOnly` ; une panne amont en `503`/`502` générique ; les
 * erreurs métier (`404 SESSION_NOT_FOUND`…) sont relayées telles quelles.
 */

import {
  assainirAppartenance,
  reponseErreurBff,
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
  type AppartenanceBff,
} from "@/lib/auth/bff-session";

export const MESSAGE_SESSIONS_INDISPONIBLE =
  "Le service des sessions est momentanément indisponible.";

export type SessionAppareilBff = {
  id: string;
  current: boolean;
  device: string;
  agent: string | null;
  ip_address: string | null;
  created_at: string;
  last_activity_at: string;
  expires_at: string;
  tenant: AppartenanceBff;
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function assainirSession(valeur: unknown): SessionAppareilBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    typeof objet.current !== "boolean" ||
    !estTexteNonVide(objet.device) ||
    !(objet.agent === null || typeof objet.agent === "string") ||
    !(objet.ip_address === null || typeof objet.ip_address === "string") ||
    !estTexteNonVide(objet.created_at) ||
    !estTexteNonVide(objet.last_activity_at) ||
    !estTexteNonVide(objet.expires_at)
  ) {
    return null;
  }
  const tenant = assainirAppartenance(objet.tenant);
  if (!tenant) return null;
  return {
    id: objet.id,
    current: objet.current,
    device: objet.device,
    agent: objet.agent,
    ip_address: objet.ip_address,
    created_at: objet.created_at,
    last_activity_at: objet.last_activity_at,
    expires_at: objet.expires_at,
    tenant,
  };
}

function lireObjetJson(texteApi: string): Record<string, unknown> | null {
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return null;
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return null;
  }
  return corps as Record<string, unknown>;
}

function reponseErreurAmont(statusApi: number, texteApi: string): Response {
  if (statusApi >= 500) {
    return reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      MESSAGE_SESSIONS_INDISPONIBLE,
    );
  }
  if (lireObjetJson(texteApi) === null) {
    return reponseIndisponible();
  }
  return relayerErreurApi(statusApi, texteApi);
}

/**
 * Traite la réponse de `GET /api/v1/auth/sessions` : ne relaie que la liste
 * assainie des sessions (`{ sessions: [...] }`).
 */
export function traiterReponseListeSessions(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) return reponseErreurAmont(statusApi, texteApi);

  const donnees = lireObjetJson(texteApi);
  if (!donnees || !Array.isArray(donnees.sessions)) {
    return reponseIndisponible();
  }
  const sessions: SessionAppareilBff[] = [];
  for (const element of donnees.sessions) {
    const session = assainirSession(element);
    if (!session) return reponseIndisponible();
    sessions.push(session);
  }
  return reponseJson(200, { sessions });
}

/**
 * Traite la réponse de `POST /api/v1/auth/sessions/revoke-others` : ne relaie
 * que le compteur `{ revoked_count }` (entier positif ou nul).
 */
export function traiterReponseRevocationAutres(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) return reponseErreurAmont(statusApi, texteApi);

  const donnees = lireObjetJson(texteApi);
  const compte = donnees?.revoked_count;
  if (
    typeof compte !== "number" ||
    !Number.isInteger(compte) ||
    compte < 0
  ) {
    return reponseIndisponible();
  }
  return reponseJson(200, { revoked_count: compte });
}
