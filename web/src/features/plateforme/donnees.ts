/** Formes de l'API de pilotage de la plateforme et libellés associés (contrats § 4.11). */

import type {
  Abonnement,
  FacturePlateforme,
  StatutAbonnement,
} from "@/features/abonnements/types";
import type {
  PremiereInvitation,
  StatutTenant,
  TypeEtablissement,
} from "@/lib/api/plateforme";
import type { Currency } from "@/lib/format";

export const CHEMIN_VUE = "/platform/overview";
export const CHEMIN_ECOLES = "/platform/tenants";
export const CHEMIN_DEPENSES = "/platform/expenses";
export const CHEMIN_RESULTAT = "/platform/reports/result";
export const CHEMIN_REGLAGES = "/platform/settings";
export const CHEMIN_MESSAGES = "/platform/messages";
export const CHEMIN_COMPTES = "/platform/accounts";
export const CHEMIN_JOURNAL = "/platform/audit/events";

export type VueEnsemble = {
  schools: Record<
    "total" | "active" | "configuration" | "suspended" | "archived",
    number
  >;
  active_students: number;
  accounts: { active: number; seen_30_days: number };
  subscriptions: Record<
    "trial" | "active" | "past_due" | "suspended" | "without",
    number
  >;
  due_30_days: {
    total: number;
    items: {
      subscription_id: string;
      tenant: { id: string; name: string };
      plan: string;
      status: StatutAbonnement;
      /** Fin de la période ou, en retard de paiement, du délai de grâce. */
      due_on: string;
      days_left: number;
      /** L'accès de l'école se ferme si personne ne fait rien. */
      closes: boolean;
    }[];
  };
  receivables: {
    currency: Currency;
    outstanding_minor: number;
    overdue_minor: number;
    overdue_count: number;
  }[];
  recent_schools: {
    id: string;
    name: string;
    status: StatutTenant;
    created_at: string;
  }[];
  incidents: {
    /** Depuis sept jours. */
    abandoned_tasks: number;
    /** `null` : ce programme n'a encore jamais tourné. */
    worker_silent_seconds: number | null;
    last_message: { id: string; title: string; created_at: string } | null;
  };
};

export type EtapeEcole = {
  id: string;
  action: string;
  reason: string | null;
  cause: string | null;
  actor: string | null;
  automatic: boolean;
  created_at: string;
};

export type FicheEcole = {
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
  student_count: number;
  account_count: number;
  first_invitation: PremiereInvitation;
  owners: string[];
  application_contact: {
    name: string;
    role: string;
    email: string;
    phone: string;
    city: string;
    province: string;
  } | null;
  subscription: Abonnement | null;
  /** Absent pour qui ne lit pas la facturation. */
  invoices: { total: number; items: FacturePlateforme[] } | null;
  history: EtapeEcole[];
};

export type CategorieDepense =
  | "hosting"
  | "messaging"
  | "staff"
  | "services"
  | "communication"
  | "travel"
  | "equipment"
  | "bank_fees"
  | "taxes"
  | "other";

export const CATEGORIES_DEPENSE: Record<CategorieDepense, string> = {
  hosting: "Hébergement",
  messaging: "SMS et e-mails",
  staff: "Personnel",
  services: "Prestataires",
  communication: "Communication",
  travel: "Déplacements",
  equipment: "Matériel",
  bank_fees: "Frais bancaires",
  taxes: "Taxes",
  other: "Autre",
};

export type DepensePlateforme = {
  id: string;
  number: string;
  category: CategorieDepense;
  beneficiary: string;
  /** Négatif pour une contre-écriture. */
  amount_minor: number;
  currency: Currency;
  spent_on: string;
  reference: string | null;
  reason: string;
  reverses: { id: string; number: string } | null;
  reversed_by: {
    id: string;
    number: string;
    spent_on: string;
    reason: string;
  } | null;
  recorded_by: string;
};

type Sommes = {
  invoiced_minor: number;
  collected_minor: number;
  spent_minor: number;
  result_minor: number;
};

export type ResultatPlateforme = {
  from: string;
  to: string;
  currencies: (Sommes & {
    currency: Currency;
    months: (Sommes & { month: string })[];
    spent_by_category: { category: CategorieDepense; amount_minor: number }[];
  })[];
};

export type Reglages = {
  publisher_name: string;
  publisher_details: string | null;
  support_email: string | null;
  default_trial_days: number;
  default_grace_days: number;
  support_max_minutes: number;
  version: number;
};

export type MessagePlateforme = {
  id: string;
  title: string;
  body: string;
  to_all: boolean;
  sent_by: string;
  created_at: string;
  school_count: number;
  recipient_count: number;
  /** Écoles que l'envoi n'a pas encore atteintes. */
  pending_count: number;
  /** Écoles atteintes, mais sans personne à prévenir. */
  without_recipient: number;
  schools: { id: string; name: string }[];
};

export type RolePlateforme = "SUPER_ADMIN" | "SUPER_COMPTABLE";

export const ROLES_PLATEFORME: Record<
  RolePlateforme,
  { libelle: string; pouvoir: string }
> = {
  SUPER_ADMIN: {
    libelle: "Super-administrateur",
    pouvoir:
      "Ouvre et suspend les écoles, gère les offres, les abonnements, les comptes et les réglages.",
  },
  SUPER_COMPTABLE: {
    libelle: "Super-comptable",
    pouvoir:
      "Encaisse les factures, saisit les dépenses et lit le résultat. N'administre aucune école.",
  },
};

export type ComptePlateforme = {
  user_id: string;
  email: string;
  status: string;
  mfa_enabled: boolean;
  last_login_at: string | null;
  mine: boolean;
  roles: {
    code: RolePlateforme;
    granted_at: string;
    granted_by: string | null;
  }[];
};

export type ActePlateforme = {
  id: string;
  created_at: string;
  actor_user_id: string | null;
  actor_email: string | null;
  action: string;
  result: "success" | "failure" | "refused";
  resource_type: string;
  resource_id: string | null;
  request_id: string | null;
  ip_address: string | null;
  device: string | null;
  before_data: Record<string, unknown> | null;
  after_data: Record<string, unknown> | null;
  metadata: Record<string, unknown>;
  tenant: { id: string; name: string } | null;
};

export const TYPES_ECOLE: Record<TypeEtablissement, string> = {
  maternelle: "Maternelle",
  primaire: "Primaire",
  secondaire: "Secondaire",
  mixte: "Mixte",
};

const PAYS = new Intl.DisplayNames(["fr"], { type: "region" });

/** « République démocratique du Congo » pour `CD` ; le code s'il est inconnu. */
export function nomPays(code: string | null): string | null {
  if (!code) return null;
  try {
    return PAYS.of(code) ?? code;
  } catch {
    return code;
  }
}

/** Ce qui a changé l'état d'une école, en clair. */
export function libelleEtape({ action, cause }: EtapeEcole): string {
  switch (action) {
    case "tenant.application_accepted":
      return "Demande d'inscription acceptée";
    case "tenant.provisioned":
      return "École créée";
    case "tenant.activated":
      return "École ouverte";
    case "tenant.archived":
      return "École archivée";
    case "tenant.reactivated":
      return cause ? "Accès rétabli avec l'abonnement" : "École réactivée";
    case "tenant.suspended":
      switch (cause) {
        case "expired":
          return "Suspendue à la fin de l'abonnement";
        case "cancelled":
          return "Suspendue à la résiliation";
        case "suspended":
          return "Suspendue avec l'abonnement";
        default:
          return "École suspendue";
      }
    default:
      return action;
  }
}
