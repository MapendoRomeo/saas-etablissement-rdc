/** Contrat de `GET /api/v1/me` : tout ce que la coque sait de l'utilisateur. */

export type StatutAnnee = "planned" | "active" | "closed" | "archived";

export type AnneeScolaire = {
  id: string;
  name: string;
  status: StatutAnnee;
};

export type PeriodeScolaire = {
  id: string;
  name: string;
  status: string;
  parent_period_id: string | null;
};

export type RoleSession = {
  kind: "system" | "custom";
  code: string;
  name: string;
};

export type Session = {
  user: {
    id: string;
    email: string;
    /** L'adresse n'a jamais été prouvée : ce compte ne reçoit aucun message. */
    email_verified?: boolean;
  };
  /** Rôle sensible : l'écran se couvre après une longue absence (UX § 15.2). */
  idle_lock?: boolean;
  tenant: {
    id: string;
    name: string;
    base_currency: "USD" | "CDF";
    timezone: string;
    status: string;
  };
  membership_id: string;
  is_owner: boolean;
  roles: RoleSession[];
  permissions: string[];
  person: { id: string; display_name: string } | null;
  profiles: {
    teacher_id: string | null;
    student_id: string | null;
    guardian_id: string | null;
    employee_id: string | null;
  };
  current_year: AnneeScolaire | null;
  periods: PeriodeScolaire[];
  platform_permissions: string[];
  /** Modules souscrits ; absent : aucun abonnement ne restreint l'école. */
  modules?: string[];
  /** Permissions qui ne valent que pour certaines classes. */
  limited_permissions?: string[];
};

/** Nom affiché : la personne liée au compte, sinon l'adresse e-mail. */
export function nomAffiche(session: Session): string {
  return session.person?.display_name || session.user.email;
}
