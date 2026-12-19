/**
 * Appels client de la gestion des sessions et appareils via le BFF Next.js
 * (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : les relais
 * same-origin `/api/auth/sessions*` transmettent aux endpoints
 * `/api/v1/auth/sessions*`. Les jetons de session restent dans les cookies
 * `HttpOnly` gérés par le BFF. Les erreurs sont traduites à partir de leur code
 * stable ; le message brut du serveur n'est jamais affiché.
 */

import type { AppartenanceActive } from "@/lib/api/auth";

/** Route BFF same-origin de la liste des sessions de l'utilisateur connecté. */
export const ROUTE_BFF_SESSIONS = "/api/auth/sessions";

/** Route BFF same-origin de révocation d'une session. */
export const ROUTE_BFF_REVOCATION_SESSION = "/api/auth/sessions/revoke";

/** Route BFF same-origin de révocation de toutes les autres sessions. */
export const ROUTE_BFF_REVOCATION_AUTRES =
  "/api/auth/sessions/revoke-others";

/** Session/appareil actif de l'utilisateur connecté. */
export type SessionAppareil = {
  id: string;
  current: boolean;
  device: string;
  agent: string | null;
  ip_address: string | null;
  created_at: string;
  last_activity_at: string;
  expires_at: string;
  tenant: AppartenanceActive;
};

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
};

/** Résultat normalisé de la liste des sessions (jamais d'exception). */
export type ResultatListeSessions =
  | { ok: true; donnees: SessionAppareil[] }
  | EchecAppel;

/** Résultat normalisé de la révocation d'une session. */
export type ResultatRevocationSession = { ok: true } | EchecAppel;

/** Résultat normalisé de la révocation de toutes les autres sessions. */
export type ResultatRevocationAutres =
  | { ok: true; revokedCount: number }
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

function normaliserSessionAppareil(
  valeur: unknown,
): SessionAppareil | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const session = valeur as Record<string, unknown>;
  if (
    typeof session.id !== "string" ||
    session.id.trim() === "" ||
    typeof session.current !== "boolean" ||
    typeof session.device !== "string" ||
    session.device.trim() === "" ||
    !(session.agent === null || typeof session.agent === "string") ||
    !(session.ip_address === null || typeof session.ip_address === "string") ||
    typeof session.created_at !== "string" ||
    typeof session.last_activity_at !== "string" ||
    typeof session.expires_at !== "string" ||
    !estAppartenance(session.tenant)
  ) {
    return null;
  }
  return {
    id: session.id,
    current: session.current,
    device: session.device,
    agent: session.agent,
    ip_address: session.ip_address,
    created_at: session.created_at,
    last_activity_at: session.last_activity_at,
    expires_at: session.expires_at,
    tenant: {
      membership_id: session.tenant.membership_id,
      tenant_id: session.tenant.tenant_id,
      tenant_name: session.tenant.tenant_name,
    },
  };
}

function normaliserListeSessions(corps: unknown): SessionAppareil[] | null {
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (!Array.isArray(donnees.sessions)) return null;
  const resultat: SessionAppareil[] = [];
  for (const element of donnees.sessions) {
    const session = normaliserSessionAppareil(element);
    if (!session) return null;
    resultat.push(session);
  }
  return resultat;
}

function resultatEchec(reponse: Response, corps: unknown): EchecAppel {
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

async function lireCorpsJson(reponse: Response): Promise<unknown> {
  try {
    return await reponse.json();
  } catch {
    return null;
  }
}

/** Charge la liste des sessions actives de l'utilisateur connecté. */
export async function listerSessions(): Promise<ResultatListeSessions> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_SESSIONS, {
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
    const sessions = normaliserListeSessions(corps);
    if (sessions) {
      return { ok: true, donnees: sessions };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}

/** Révoque une session précise de l'utilisateur connecté. */
export async function revoquerSession(
  sessionId: string,
): Promise<ResultatRevocationSession> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_REVOCATION_SESSION, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ session_id: sessionId }),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  if (reponse.ok) {
    return { ok: true };
  }

  const corps = await lireCorpsJson(reponse);
  return resultatEchec(reponse, corps);
}

/**
 * Révoque toutes les sessions actives de l'utilisateur connecté excepté la
 * session courante et retourne le nombre de sessions révoquées.
 */
export async function revoquerAutresSessions(): Promise<ResultatRevocationAutres> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_REVOCATION_AUTRES, {
      method: "POST",
      headers: { Accept: "application/json" },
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
    const compte = donnees.revoked_count;
    if (typeof compte === "number" && Number.isInteger(compte) && compte >= 0) {
      return { ok: true, revokedCount: compte };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}
