/**
 * Appels client du domaine IAM via le BFF Next.js (guide frontend § C.5).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : le relais
 * same-origin `/api/invitations/accept` transmet au backend `POST
 * /api/v1/invitations/accept`. Les erreurs sont traduites à partir de leur
 * code stable ; le message brut du serveur n'est jamais affiché.
 */

/** Route BFF same-origin d'activation d'invitation (relais `route.ts`). */
export const ROUTE_BFF_ACTIVATION = "/api/invitations/accept";

/** Réponse de l'API lors d'une activation réussie. */
export type ActivationReussie = {
  user_id: string;
  tenant_id: string;
  membership_id: string;
  role_code: string;
  account_created: boolean;
  /** Faux : le compte existait déjà et garde son mot de passe. */
  password_set: boolean;
  /** Faux : la plateforme n'a pas encore ouvert l'établissement. */
  tenant_active: boolean;
};

/** Résultat normalisé d'un appel d'activation (jamais d'exception). */
export type ResultatActivation =
  | { ok: true; donnees: ActivationReussie }
  | { ok: false; code: string; details: string[]; requestId?: string };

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

function estActivationReussie(corps: unknown): corps is ActivationReussie {
  if (typeof corps !== "object" || corps === null) return false;
  const donnees = corps as Record<string, unknown>;
  return (
    typeof donnees.user_id === "string" &&
    typeof donnees.tenant_id === "string" &&
    typeof donnees.membership_id === "string" &&
    typeof donnees.role_code === "string" &&
    typeof donnees.account_created === "boolean" &&
    typeof donnees.password_set === "boolean" &&
    typeof donnees.tenant_active === "boolean"
  );
}

/**
 * Accepte une invitation : envoie `{ token, password }` au BFF et normalise la
 * réponse (succès typé ou code d'erreur stable). Le mot de passe n'est jamais
 * journalisé ni conservé dans l'état après succès.
 */
export async function accepterInvitation(
  token: string,
  password: string,
): Promise<ResultatActivation> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_ACTIVATION, {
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

  let corps: unknown = null;
  try {
    corps = await reponse.json();
  } catch {
    corps = null;
  }

  if (reponse.ok) {
    if (estActivationReussie(corps)) {
      return {
        ok: true,
        donnees: {
          user_id: corps.user_id,
          tenant_id: corps.tenant_id,
          membership_id: corps.membership_id,
          role_code: corps.role_code,
          account_created: corps.account_created,
          password_set: corps.password_set,
          tenant_active: corps.tenant_active,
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
  };
}
