import {
  listerRolesPersonnalises,
  listerRolesSysteme,
} from "@/lib/api/roles";
import type { PorteeRole } from "@/lib/roles/portee";

/** Rôle qu'on peut donner : par une attribution ou par une invitation. */
export type OptionRole = {
  cle: string;
  customRoleId: string | null;
  code: string;
  name: string;
  description: string;
  permissions: string[];
  secondFacteur: boolean;
  /** Pourquoi cette école ne peut pas le donner. */
  indisponible?: string;
  /** Il faut choisir où il vaut (PRD § 9.2, « classes affectées »). */
  porteeDemandee: boolean;
  /** Codes des niveaux auxquels il se limite d'ordinaire (PRD § 9.2). */
  niveauxProposes: string[];
  /** Cibles d'un rôle personnalisé limité ; vide = toute l'école. */
  portees: PorteeRole[];
};

export type ResultatOptionsRole =
  | { ok: true; options: OptionRole[] }
  | { ok: false; code: string; requestId?: string };

/**
 * Rôles système, puis rôles personnalisés actifs. Un refus ou une panne de ces derniers
 * ne bloque pas les premiers : l'API valide de toute façon le rôle choisi.
 */
export async function chargerOptionsRole(): Promise<ResultatOptionsRole> {
  const systeme = await listerRolesSysteme();
  if (!systeme.ok) return systeme;
  const options = systeme.donnees.map<OptionRole>((role) => ({
    cle: `system:${role.code}`,
    customRoleId: null,
    code: role.code,
    name: role.name,
    description: role.description,
    permissions: role.permissions,
    secondFacteur: role.mfa_required === true,
    indisponible: role.not_applicable,
    porteeDemandee: role.scope_required === true,
    niveauxProposes: role.suggested_levels ?? [],
    portees: [],
  }));
  const personnalises = await listerRolesPersonnalises();
  if (!personnalises.ok) {
    return personnalises.code === "SESSION_INVALID"
      ? personnalises
      : { ok: true, options };
  }
  for (const role of personnalises.donnees) {
    if (!role.active || options.some(({ code }) => code === role.code)) continue;
    options.push({
      cle: `custom:${role.id}`,
      customRoleId: role.id,
      code: role.code,
      name: role.name,
      description: role.description,
      permissions: role.permissions,
      secondFacteur: role.mfa_required === true,
      porteeDemandee: false,
      niveauxProposes: [],
      portees: role.scopes,
    });
  }
  return { ok: true, options };
}
