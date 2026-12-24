/**
 * Appels client du provisionnement des établissements via le BFF Next.js
 * (US-05-01, FR-SAAS-001..003, UX-PLAT-01).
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
