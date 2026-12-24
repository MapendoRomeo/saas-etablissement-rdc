/**
 * BFF — assainissement du provisionnement d'un établissement par la
 * plateforme (US-05-01, FR-SAAS-001..003, FR-SAAS-011, UX-PLAT-01).
 *
 * `POST /api/platform/tenants` relaie `POST /api/v1/platform/tenants`
 * (permission globale `saas.tenant.approve`). La saisie est limitée à une
 * liste blanche (`name`, `establishment_type`, `country`, `domain`,
 * `initial_admin_email`, `expires_in_hours` facultatif) : toute autre clé est
 * ignorée et la validation métier reste celle de l'API.
 *
 * La réponse `201` est assainie : seuls le tenant créé en état
 * `configuration`, l'invitation de l'administrateur initial (rôle
 * `PROMOTEUR`, marqueur `is_initial_admin`) et `invitation_email_sent` sont
 * relayés. Le jeton brut `invitation_token` n'est JAMAIS renvoyé au
 * navigateur : le lien d'activation part uniquement par e-mail.
 *
 * Une réponse `401` de l'API devient `401 SESSION_INVALID` avec purge des
 * cookies `HttpOnly` ; une panne amont devient `503` générique ; une réponse
 * inattendue ou illisible devient `502` générique ; les erreurs métier
 * (`403 FORBIDDEN`, `409 DOMAIN_ALREADY_USED`, `422 VALIDATION_ERROR`) sont
 * relayées telles quelles.
 */

import {
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
} from "@/lib/auth/bff-session";
import { traiterErreurAmont } from "@/lib/auth/bff-utilisateurs";

export const MESSAGE_PROVISIONNEMENT_INDISPONIBLE =
  "Le provisionnement des établissements est momentanément indisponible.";

const TAILLE_SAISIE_MAX = 8_192;

const TYPES_ETABLISSEMENT = new Set([
  "maternelle",
  "primaire",
  "secondaire",
  "mixte",
]);

export type TenantProvisionneBff = {
  id: string;
  code: string;
  name: string;
  status: "configuration";
  establishment_type: "maternelle" | "primaire" | "secondaire" | "mixte";
  country: string;
  domain: string;
};

export type InvitationAdminInitialBff = {
  id: string;
  tenant_id: string;
  email: string;
  role_code: string;
  expires_at: string;
  status: "pending";
  is_initial_admin: true;
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estObjetJson(valeur: unknown): valeur is Record<string, unknown> {
  return (
    typeof valeur === "object" &&
    valeur !== null &&
    !Array.isArray(valeur)
  );
}

function assainirTenant(valeur: unknown): TenantProvisionneBff | null {
  if (!estObjetJson(valeur)) return null;
  if (
    !estTexteNonVide(valeur.id) ||
    !estTexteNonVide(valeur.code) ||
    !estTexteNonVide(valeur.name) ||
    valeur.status !== "configuration" ||
    typeof valeur.establishment_type !== "string" ||
    !TYPES_ETABLISSEMENT.has(valeur.establishment_type) ||
    typeof valeur.country !== "string" ||
    !/^[A-Z]{2}$/.test(valeur.country) ||
    !estTexteNonVide(valeur.domain)
  ) {
    return null;
  }
  return {
    id: valeur.id,
    code: valeur.code,
    name: valeur.name,
    status: "configuration",
    establishment_type: valeur.establishment_type as TenantProvisionneBff["establishment_type"],
    country: valeur.country,
    domain: valeur.domain,
  };
}

function assainirInvitationAdminInitial(
  valeur: unknown,
): InvitationAdminInitialBff | null {
  if (!estObjetJson(valeur)) return null;
  if (
    !estTexteNonVide(valeur.id) ||
    !estTexteNonVide(valeur.tenant_id) ||
    !estTexteNonVide(valeur.email) ||
    !estTexteNonVide(valeur.role_code) ||
    !estTexteNonVide(valeur.expires_at) ||
    valeur.status !== "pending" ||
    valeur.is_initial_admin !== true
  ) {
    return null;
  }
  return {
    id: valeur.id,
    tenant_id: valeur.tenant_id,
    email: valeur.email,
    role_code: valeur.role_code,
    expires_at: valeur.expires_at,
    status: "pending",
    is_initial_admin: true,
  };
}

/**
 * Traite `POST /api/v1/platform/tenants` : ne relaie que le tenant créé,
 * l'invitation de l'administrateur initial et `invitation_email_sent` ; le
 * jeton brut est retiré.
 */
export function traiterReponseProvisionnement(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 201) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_PROVISIONNEMENT_INDISPONIBLE,
    );
  }
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return reponseIndisponible();
  }
  if (!estObjetJson(corps)) return reponseIndisponible();
  const tenant = assainirTenant(corps.tenant);
  const invitation = assainirInvitationAdminInitial(corps.invitation);
  if (!tenant || !invitation || typeof corps.invitation_email_sent !== "boolean") {
    return reponseIndisponible();
  }
  return reponseJson(201, {
    tenant,
    invitation,
    invitation_email_sent: corps.invitation_email_sent,
  });
}

/**
 * Extrait et normalise la saisie de provisionnement transmise par l'écran :
 * seuls `name`, `establishment_type`, `country`, `domain`,
 * `initial_admin_email` et `expires_in_hours` (facultatif) sont relayés à
 * l'API. Toute autre clé est ignorée.
 */
export function extraireSaisieProvisionnement(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  if (texteBrut.length > TAILLE_SAISIE_MAX) {
    return {
      reponse: reponseJson(413, {
        code: "VALIDATION_ERROR",
        message: "La requête est trop volumineuse.",
        details: [],
        request_id: null,
        trace_id: null,
      }),
    };
  }
  let corps: unknown;
  try {
    corps = JSON.parse(texteBrut);
  } catch {
    corps = null;
  }
  if (!estObjetJson(corps)) {
    return {
      reponse: reponseJson(400, {
        code: "VALIDATION_ERROR",
        message: "La requête n'est pas un document JSON valide.",
        details: [],
        request_id: null,
        trace_id: null,
      }),
    };
  }
  const champsTexte = [
    "name",
    "establishment_type",
    "country",
    "domain",
    "initial_admin_email",
  ] as const;
  if (champsTexte.some((champ) => typeof corps[champ] !== "string")) {
    return {
      reponse: reponseJson(400, {
        code: "VALIDATION_ERROR",
        message: "La requête est invalide.",
        details: [],
        request_id: null,
        trace_id: null,
      }),
    };
  }
  const saisie: Record<string, unknown> = {};
  for (const champ of champsTexte) {
    saisie[champ] = String(corps[champ]).trim();
  }
  if (corps.expires_in_hours !== undefined && corps.expires_in_hours !== null) {
    if (
      typeof corps.expires_in_hours !== "number" ||
      !Number.isInteger(corps.expires_in_hours) ||
      corps.expires_in_hours <= 0
    ) {
      return {
        reponse: reponseJson(400, {
          code: "VALIDATION_ERROR",
          message: "La requête est invalide.",
          details: [],
          request_id: null,
          trace_id: null,
        }),
      };
    }
    saisie.expires_in_hours = corps.expires_in_hours;
  }
  return { corps: saisie };
}
