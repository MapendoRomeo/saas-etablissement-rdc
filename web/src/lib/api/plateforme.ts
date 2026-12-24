/**
 * Appels client du provisionnement et du cycle de vie des établissements via
 * le BFF Next.js (US-05-01, US-05-02, FR-SAAS-001..005, UX-PLAT-01,
 * UX-PLT-04).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : le relais
 * same-origin `/api/platform/tenants` transmet à
 * `POST /api/v1/platform/tenants`. Les jetons de session restent dans les
 * cookies `HttpOnly` et le jeton d'invitation brut n'est jamais renvoyé au
 * navigateur (le lien d'activation part uniquement par e-mail). Les erreurs
 * sont traduites à partir de leur code stable ; le message brut du serveur
 * n'est jamais affiché. Aucune fonction ne lève d'exception.
 */

/** Route BFF same-origin de provisionnement d'un établissement. */
export const ROUTE_BFF_PROVISIONNEMENT = "/api/platform/tenants";

export type TypeEtablissement =
  | "maternelle"
  | "primaire"
  | "secondaire"
  | "mixte";

export type TenantProvisionne = {
  id: string;
  code: string;
  name: string;
  status: "configuration";
  establishment_type: TypeEtablissement;
  country: string;
  domain: string;
};

export type InvitationAdminInitial = {
  id: string;
  tenant_id: string;
  email: string;
  role_code: string;
  expires_at: string;
  status: "pending";
  is_initial_admin: true;
};

export type SaisieProvisionnement = {
  name: string;
  establishment_type: TypeEtablissement;
  country: string;
  domain: string;
  initial_admin_email: string;
  expires_in_hours?: number;
};

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
};

export type ResultatProvisionnement =
  | {
      ok: true;
      tenant: TenantProvisionne;
      invitation: InvitationAdminInitial;
      emailSent: boolean;
    }
  | EchecAppel;

const TYPES_ETABLISSEMENT = new Set<TypeEtablissement>([
  "maternelle",
  "primaire",
  "secondaire",
  "mixte",
]);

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

function normaliserTenant(valeur: unknown): TenantProvisionne | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const tenant = valeur as Record<string, unknown>;
  if (
    typeof tenant.id !== "string" ||
    tenant.id.trim() === "" ||
    typeof tenant.code !== "string" ||
    tenant.code.trim() === "" ||
    typeof tenant.name !== "string" ||
    tenant.name.trim() === "" ||
    tenant.status !== "configuration" ||
    typeof tenant.establishment_type !== "string" ||
    !TYPES_ETABLISSEMENT.has(tenant.establishment_type as TypeEtablissement) ||
    typeof tenant.country !== "string" ||
    !/^[A-Z]{2}$/.test(tenant.country) ||
    typeof tenant.domain !== "string" ||
    tenant.domain.trim() === ""
  ) {
    return null;
  }
  return {
    id: tenant.id,
    code: tenant.code,
    name: tenant.name,
    status: "configuration",
    establishment_type: tenant.establishment_type as TypeEtablissement,
    country: tenant.country,
    domain: tenant.domain,
  };
}

function normaliserInvitationAdmin(
  valeur: unknown,
): InvitationAdminInitial | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const invitation = valeur as Record<string, unknown>;
  if (
    typeof invitation.id !== "string" ||
    invitation.id.trim() === "" ||
    typeof invitation.tenant_id !== "string" ||
    invitation.tenant_id.trim() === "" ||
    typeof invitation.email !== "string" ||
    invitation.email.trim() === "" ||
    typeof invitation.role_code !== "string" ||
    invitation.role_code.trim() === "" ||
    typeof invitation.expires_at !== "string" ||
    invitation.expires_at.trim() === "" ||
    invitation.status !== "pending" ||
    invitation.is_initial_admin !== true
  ) {
    return null;
  }
  return {
    id: invitation.id,
    tenant_id: invitation.tenant_id,
    email: invitation.email,
    role_code: invitation.role_code,
    expires_at: invitation.expires_at,
    status: "pending",
    is_initial_admin: true,
  };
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

/**
 * Crée un établissement en état `configuration` et invite son administrateur
 * initial (`saas.tenant.approve`). Le jeton d'invitation n'est jamais exposé.
 */
export async function creerTenant(
  saisie: SaisieProvisionnement,
): Promise<ResultatProvisionnement> {
  const corps: Record<string, unknown> = {
    name: saisie.name,
    establishment_type: saisie.establishment_type,
    country: saisie.country,
    domain: saisie.domain,
    initial_admin_email: saisie.initial_admin_email,
  };
  if (saisie.expires_in_hours !== undefined) {
    corps.expires_in_hours = saisie.expires_in_hours;
  }
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_PROVISIONNEMENT, {
      method: "POST",
      headers: { Accept: "application/json", "Content-Type": "application/json" },
      body: JSON.stringify(corps),
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  let corpsLu: unknown;
  try {
    corpsLu = await reponse.json();
  } catch {
    corpsLu = null;
  }
  if (!reponse.ok) return resultatEchec(reponse, corpsLu);
  if (typeof corpsLu !== "object" || corpsLu === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = corpsLu as Record<string, unknown>;
  const tenant = normaliserTenant(enveloppe.tenant);
  const invitation = normaliserInvitationAdmin(enveloppe.invitation);
  if (
    !tenant ||
    !invitation ||
    typeof enveloppe.invitation_email_sent !== "boolean"
  ) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return {
    ok: true,
    tenant,
    invitation,
    emailSent: enveloppe.invitation_email_sent,
  };
}

export const ROUTE_BFF_TENANTS = ROUTE_BFF_PROVISIONNEMENT;

export type StatutTenant =
  | "configuration"
  | "pending"
  | "active"
  | "past_due"
  | "suspended"
  | "archived";

export type TransitionTenant =
  | "activate"
  | "suspend"
  | "reactivate"
  | "archive";

export type EtablissementPlateforme = {
  id: string;
  code: string;
  name: string;
  status: StatutTenant;
  establishment_type: TypeEtablissement | null;
  country: string | null;
  domain: string | null;
  activated_at: string | null;
  suspended_at: string | null;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
};

const STATUTS_TENANT = new Set<StatutTenant>([
  "configuration",
  "pending",
  "active",
  "past_due",
  "suspended",
  "archived",
]);

function estStatutTenant(valeur: unknown): valeur is StatutTenant {
  return typeof valeur === "string" && STATUTS_TENANT.has(valeur as StatutTenant);
}

function normaliserEtablissementPlateforme(
  valeur: unknown,
): EtablissementPlateforme | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const tenant = valeur as Record<string, unknown>;
  const horodatageOuNul = (champ: unknown) =>
    champ === null ||
    (typeof champ === "string" && champ.trim() !== "");
  if (
    typeof tenant.id !== "string" ||
    tenant.id.trim() === "" ||
    typeof tenant.code !== "string" ||
    tenant.code.trim() === "" ||
    typeof tenant.name !== "string" ||
    tenant.name.trim() === "" ||
    !estStatutTenant(tenant.status) ||
    !(
      tenant.establishment_type === null ||
      (typeof tenant.establishment_type === "string" &&
        TYPES_ETABLISSEMENT.has(tenant.establishment_type as TypeEtablissement))
    ) ||
    !(
      tenant.country === null ||
      (typeof tenant.country === "string" && /^[A-Z]{2}$/.test(tenant.country))
    ) ||
    !(
      tenant.domain === null ||
      (typeof tenant.domain === "string" && tenant.domain.trim() !== "")
    ) ||
    !horodatageOuNul(tenant.activated_at) ||
    !horodatageOuNul(tenant.suspended_at) ||
    !horodatageOuNul(tenant.archived_at) ||
    typeof tenant.created_at !== "string" ||
    tenant.created_at.trim() === "" ||
    typeof tenant.updated_at !== "string" ||
    tenant.updated_at.trim() === ""
  ) {
    return null;
  }
  return {
    id: tenant.id,
    code: tenant.code,
    name: tenant.name,
    status: tenant.status,
    establishment_type:
      tenant.establishment_type === null
        ? null
        : (tenant.establishment_type as TypeEtablissement),
    country: tenant.country === null ? null : (tenant.country as string),
    domain: tenant.domain === null ? null : (tenant.domain as string),
    activated_at: tenant.activated_at as string | null,
    suspended_at: tenant.suspended_at as string | null,
    archived_at: tenant.archived_at as string | null,
    created_at: tenant.created_at,
    updated_at: tenant.updated_at,
  };
}

export type ResultatListeTenants =
  | { ok: true; tenants: EtablissementPlateforme[] }
  | EchecAppel;

export type ResultatTransitionTenant =
  | {
      ok: true;
      tenant: EtablissementPlateforme;
      previousStatus: StatutTenant;
      sessionsRevoked: number;
    }
  | EchecAppel;

/** Liste des établissements de la plateforme (`saas.tenant.read`). */
export async function listerTenants(): Promise<ResultatListeTenants> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_TENANTS, {
      method: "GET",
      headers: { Accept: "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  let corpsLu: unknown;
  try {
    corpsLu = await reponse.json();
  } catch {
    corpsLu = null;
  }
  if (!reponse.ok) return resultatEchec(reponse, corpsLu);
  if (typeof corpsLu !== "object" || corpsLu === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = corpsLu as Record<string, unknown>;
  if (!Array.isArray(enveloppe.tenants)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const tenants: EtablissementPlateforme[] = [];
  for (const element of enveloppe.tenants) {
    const tenant = normaliserEtablissementPlateforme(element);
    if (!tenant) return { ok: false, code: "INTERNAL_ERROR", details: [] };
    tenants.push(tenant);
  }
  return { ok: true, tenants };
}

/**
 * Applique une transition motivée (`activate`, `suspend`, `reactivate`,
 * `archive`) à un établissement. Ne lève jamais d'exception.
 */
export async function changerStatutTenant(
  tenantId: string,
  transition: TransitionTenant,
  motif: string,
): Promise<ResultatTransitionTenant> {
  let reponse: Response;
  try {
    reponse = await fetch(
      `${ROUTE_BFF_TENANTS}/${encodeURIComponent(tenantId)}/${transition}`,
      {
        method: "POST",
        headers: {
          Accept: "application/json",
          "Content-Type": "application/json",
        },
        body: JSON.stringify({ reason: motif }),
        cache: "no-store",
        credentials: "same-origin",
      },
    );
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  let corpsLu: unknown;
  try {
    corpsLu = await reponse.json();
  } catch {
    corpsLu = null;
  }
  if (!reponse.ok) return resultatEchec(reponse, corpsLu);
  if (typeof corpsLu !== "object" || corpsLu === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = corpsLu as Record<string, unknown>;
  const tenant = normaliserEtablissementPlateforme(enveloppe.tenant);
  if (
    !tenant ||
    !estStatutTenant(enveloppe.previous_status) ||
    typeof enveloppe.sessions_revoked !== "number" ||
    !Number.isInteger(enveloppe.sessions_revoked) ||
    enveloppe.sessions_revoked < 0
  ) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return {
    ok: true,
    tenant,
    previousStatus: enveloppe.previous_status,
    sessionsRevoked: enveloppe.sessions_revoked,
  };
}
