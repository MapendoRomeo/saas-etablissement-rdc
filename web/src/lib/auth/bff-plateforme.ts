/**
 * BFF — assainissement du provisionnement et du cycle de vie d'un
 * établissement par la plateforme (US-05-01, US-05-02, FR-SAAS-001..005,
 * FR-SAAS-011, UX-PLAT-01, UX-PLT-04).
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
import {
  traiterErreurAmont,
  traiterReponsePage,
} from "@/lib/auth/bff-utilisateurs";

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

export const MESSAGE_CYCLE_VIE_INDISPONIBLE =
  "La gestion du cycle de vie des établissements est momentanément indisponible.";
export const MESSAGE_TENANT_INTROUVABLE = "Cet établissement est introuvable.";

const TAILLE_MOTIF_MAX_BRUT = 4_096;
const NOMBRE_MOTIF_MIN = 5;
const NOMBRE_MOTIF_MAX = 500;

const STATUTS_TENANT = new Set([
  "configuration",
  "pending",
  "active",
  "past_due",
  "suspended",
  "archived",
]);

const TRANSITIONS_TENANT = new Set([
  "activate",
  "suspend",
  "reactivate",
  "archive",
]);

const FORMAT_UUID =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export type StatutTenantBff =
  | "configuration"
  | "pending"
  | "active"
  | "past_due"
  | "suspended"
  | "archived";

export type TransitionTenantBff =
  | "activate"
  | "suspend"
  | "reactivate"
  | "archive";

const STATUTS_INVITATION = new Set([
  "pending",
  "expired",
  "accepted",
  "revoked",
]);

/** Où en est l'invitation du premier administrateur. */
export type PremiereInvitationBff = {
  status: string | null;
  email: string | null;
  expires_at: string | null;
  owner_active: boolean;
};

export type EtablissementPlateformeBff = {
  id: string;
  code: string;
  name: string;
  status: StatutTenantBff;
  establishment_type: string | null;
  country: string | null;
  domain: string | null;
  activated_at: string | null;
  suspended_at: string | null;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
  first_invitation?: PremiereInvitationBff;
};

/** Un identifiant d'établissement est un UUID ; tout autre chemin est refusé. */
export function estIdentifiantTenantValide(valeur: string): boolean {
  return FORMAT_UUID.test(valeur);
}

/** Une transition de cycle de vie appartient à la liste blanche. */
export function estTransitionTenantValide(valeur: string): boolean {
  return TRANSITIONS_TENANT.has(valeur);
}

function estStatutTenant(valeur: unknown): valeur is StatutTenantBff {
  return typeof valeur === "string" && STATUTS_TENANT.has(valeur);
}

function estHorodatageOuNul(valeur: unknown): valeur is string | null {
  return valeur === null || estTexteNonVide(valeur);
}

function assainirPremiereInvitation(
  valeur: unknown,
): PremiereInvitationBff | null {
  if (
    !estObjetJson(valeur) ||
    !(
      valeur.status === null ||
      (typeof valeur.status === "string" && STATUTS_INVITATION.has(valeur.status))
    ) ||
    !(valeur.email === null || estTexteNonVide(valeur.email)) ||
    !estHorodatageOuNul(valeur.expires_at) ||
    typeof valeur.owner_active !== "boolean"
  ) {
    return null;
  }
  return {
    status: valeur.status,
    email: valeur.email,
    expires_at: valeur.expires_at,
    owner_active: valeur.owner_active,
  };
}

function assainirEtablissementPlateforme(
  valeur: unknown,
): EtablissementPlateformeBff | null {
  if (!estObjetJson(valeur)) return null;
  if (
    !estTexteNonVide(valeur.id) ||
    !estTexteNonVide(valeur.code) ||
    !estTexteNonVide(valeur.name) ||
    !estStatutTenant(valeur.status) ||
    !(
      valeur.establishment_type === null ||
      (typeof valeur.establishment_type === "string" &&
        TYPES_ETABLISSEMENT.has(valeur.establishment_type))
    ) ||
    !(valeur.country === null || /^[A-Z]{2}$/.test(String(valeur.country))) ||
    !(valeur.domain === null || estTexteNonVide(valeur.domain)) ||
    !estHorodatageOuNul(valeur.activated_at) ||
    !estHorodatageOuNul(valeur.suspended_at) ||
    !estHorodatageOuNul(valeur.archived_at) ||
    !estTexteNonVide(valeur.created_at) ||
    !estTexteNonVide(valeur.updated_at)
  ) {
    return null;
  }
  const invitation = assainirPremiereInvitation(valeur.first_invitation);
  return {
    ...(invitation ? { first_invitation: invitation } : {}),
    id: valeur.id,
    code: valeur.code,
    name: valeur.name,
    status: valeur.status,
    establishment_type:
      valeur.establishment_type === null
        ? null
        : (valeur.establishment_type as string),
    country: valeur.country === null ? null : String(valeur.country),
    domain: valeur.domain === null ? null : (valeur.domain as string),
    activated_at: valeur.activated_at as string | null,
    suspended_at: valeur.suspended_at as string | null,
    archived_at: valeur.archived_at as string | null,
    created_at: valeur.created_at,
    updated_at: valeur.updated_at,
  };
}

function reponseValidationTransition(
  status: number,
  message: string,
): Response {
  return reponseJson(status, {
    code: "VALIDATION_ERROR",
    message,
    details: [],
    request_id: null,
    trace_id: null,
  });
}

/**
 * Extrait et valide la saisie d'une transition : seul `reason` (chaîne
 * nettoyée de 5 à 500 caractères) est relayé à l'API. Toute autre clé est
 * ignorée.
 */
export function extraireSaisieTransition(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  if (texteBrut.length > TAILLE_MOTIF_MAX_BRUT) {
    return {
      reponse: reponseValidationTransition(
        413,
        "La requête est trop volumineuse.",
      ),
    };
  }
  let corps: unknown;
  try {
    corps = JSON.parse(texteBrut);
  } catch {
    corps = null;
  }
  if (!estObjetJson(corps) || typeof corps.reason !== "string") {
    return {
      reponse: reponseValidationTransition(
        400,
        "La requête n'est pas un document JSON valide.",
      ),
    };
  }
  const motif = corps.reason.trim();
  const longueur = [...motif].length;
  if (longueur < NOMBRE_MOTIF_MIN || longueur > NOMBRE_MOTIF_MAX) {
    return {
      reponse: reponseJson(400, {
        code: "VALIDATION_ERROR",
        message: "Le motif du changement d'état est invalide.",
        details: [
          `reason : Le motif du changement d'état doit contenir entre ${NOMBRE_MOTIF_MIN} et ${NOMBRE_MOTIF_MAX} caractères.`,
        ],
        request_id: null,
        trace_id: null,
      }),
    };
  }
  return { corps: { reason: motif } };
}

/** Traite `GET /api/v1/platform/tenants` : une page d'établissements assainis. */
export function traiterReponseListeTenants(
  texteApi: string,
  statusApi: number,
): Response {
  return traiterReponsePage(
    texteApi,
    statusApi,
    assainirEtablissementPlateforme,
    MESSAGE_CYCLE_VIE_INDISPONIBLE,
  );
}

/**
 * Traite `POST /api/v1/platform/tenants/{id}/{action}` : ne relaie que
 * l'établissement mis à jour, le statut précédent et le nombre de sessions
 * révoquées.
 */
export function traiterReponseTransitionTenant(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_CYCLE_VIE_INDISPONIBLE,
    );
  }
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return reponseIndisponible();
  }
  if (!estObjetJson(corps)) return reponseIndisponible();
  const tenant = assainirEtablissementPlateforme(corps.tenant);
  if (
    !tenant ||
    !estStatutTenant(corps.previous_status) ||
    typeof corps.sessions_revoked !== "number" ||
    !Number.isInteger(corps.sessions_revoked) ||
    corps.sessions_revoked < 0
  ) {
    return reponseIndisponible();
  }
  return reponseJson(200, {
    tenant,
    previous_status: corps.previous_status,
    sessions_revoked: corps.sessions_revoked,
  });
}
