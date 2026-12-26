import type { Session } from "@/lib/session/types";

export type Permissions = {
  peut: (code: string) => boolean;
  /** Au moins une des permissions. */
  peutUn: (codes: readonly string[]) => boolean;
  peutTout: (codes: readonly string[]) => boolean;
  /** L'école a souscrit ce module ; sinon l'API refuserait la lecture. */
  souscrit: (module: string) => boolean;
};

/**
 * Permissions qui portent sur des données communes à toute l'école : l'API les
 * refuse à un rôle limité à certaines classes. Un test compare cette liste au
 * code du serveur.
 */
export const PERMISSIONS_COMMUNES: ReadonlySet<string> = new Set([
  "academic.structure.manage",
  "academic.subject.manage",
  "academic.timetable_slot.manage",
  "academic.year.manage",
  "audit.read",
  "contract.create",
  "contract.read",
  "contract.update",
  "employee.create",
  "employee.read",
  "employee.update",
  "exchange_rate.manage",
  "expense.manage",
  "expense.read",
  "fee.manage",
  "payroll.approve",
  "payroll.create",
  "payroll.pay",
  "payroll.read",
  "reportcard.template.manage",
  "salary.manage",
  "salary.read",
  "teacher.manage",
  "tenant.settings.update",
  "user.create",
  "user.disable",
  "user.read",
  "user.session.revoke",
]);

/** Permissions d'affichage d'une session ; l'API reste seule juge. */
export function permissionsDe(session: Session): Permissions {
  const detenues = new Set([
    ...session.permissions,
    ...session.platform_permissions,
  ]);
  const limitees = new Set(session.limited_permissions);
  const peut = (code: string) =>
    (detenues.has(code) &&
      !(limitees.has(code) && PERMISSIONS_COMMUNES.has(code))) ||
    // Le propriétaire détient tous les droits de son établissement, jamais
    // ceux de la plateforme.
    (session.is_owner && !code.startsWith("saas."));
  return {
    peut,
    peutUn: (codes) => codes.some(peut),
    peutTout: (codes) => codes.every(peut),
    souscrit: (module) => session.modules?.includes(module) ?? true,
  };
}
