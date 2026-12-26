/** Formes de l'API de la plateforme (contrats § 4.11) et libellés associés. */

import {
  Ban,
  CircleAlert,
  CircleCheck,
  CirclePause,
  Clock,
  type LucideIcon,
} from "lucide-react";
import type { StatusTone } from "@/components/patterns/status-badge";
import { formatMontant, type Currency } from "@/lib/format";

export type Rythme = "monthly" | "quarterly" | "yearly";

export type Offre = {
  id: string;
  code: string;
  name: string;
  description: string | null;
  billing_interval: Rythme;
  price_minor: number;
  currency: Currency;
  max_students: number | null;
  trial_days: number;
  payment_terms_days: number;
  grace_days: number;
  reminder_days: number;
  active: boolean;
  modules: string[];
  subscriber_count: number;
  version: number;
};

export type ModuleCatalogue = {
  code: string;
  name: string;
  description: string;
  /** Toujours inclus : les autres modules en dépendent. */
  core: boolean;
};

export type OffresEtModules = {
  items: Offre[];
  modules: ModuleCatalogue[];
  /** Délais proposés pour une offre nouvelle (Paramètres de la plateforme). */
  defaults: { trial_days: number; grace_days: number };
};

export type StatutAbonnement =
  | "trial"
  | "active"
  | "past_due"
  | "suspended"
  | "cancelled"
  | "expired";

export type EvenementAbonnement = {
  id: string;
  type: string;
  from_status: StatutAbonnement | null;
  to_status: StatutAbonnement;
  reason: string | null;
  details: Record<string, unknown>;
  automatic: boolean;
  /** Adresse de la personne qui a décidé ; absente pour une échéance. */
  actor: string | null;
  created_at: string;
};

export type EtablissementResume = {
  id: string;
  code: string;
  name: string;
  status: string;
};

export type Abonnement = {
  id: string;
  tenant: EtablissementResume;
  plan: { id: string; code: string; name: string };
  status: StatutAbonnement;
  billing_interval: Rythme;
  price_minor: number;
  currency: Currency;
  max_students: number | null;
  student_count: number | null;
  student_count_at: string | null;
  start_date: string;
  trial_end: string | null;
  current_period_start: string;
  current_period_end: string;
  days_left: number;
  due_soon: boolean;
  auto_renew: boolean;
  grace_until: string | null;
  suspension_cause?: "unpaid" | "decision" | null;
  cancellation_requested_at: string | null;
  cancellation_reason?: string | null;
  ended_at: string | null;
  overdue_invoices: number;
  modules: string[];
  version: number;
  events?: EvenementAbonnement[];
};

export type SyntheseAbonnements = {
  open: number;
  trial: number;
  past_due: number;
  suspended: number;
  due_soon: number;
  without_subscription: number;
};

export type BilanEcheances = {
  processed: number;
  renewed: number;
  invoices_issued: number;
  past_due: number;
  suspended: number;
  regularized: number;
  ended: number;
  reminded: number;
  failed: number;
};

export type StatutFacture = "issued" | "partially_paid" | "paid" | "void";

export type Reglement = {
  id: string;
  receipt_number: string;
  amount_minor: number;
  currency: Currency;
  invoice_amount_minor: number;
  exchange_rate: string | null;
  method: ModeReglement;
  reference: string | null;
  paid_on: string;
};

export type AvoirFacture = {
  id: string;
  number: string;
  amount_minor: number;
  currency: Currency;
  reason: string;
  created_at: string;
};

export type FacturePlateforme = {
  id: string;
  number: string;
  subscription_id: string;
  tenant: { id: string; name: string };
  description: string;
  period_start: string;
  period_end: string;
  issue_date: string;
  due_date: string;
  currency: Currency;
  amount_minor: number;
  credited_minor: number;
  paid_minor: number;
  balance_minor: number;
  status: StatutFacture;
  overdue: boolean;
  paid_at: string | null;
  version: number;
};

export type FactureComplete = FacturePlateforme & {
  payments: Reglement[];
  credit_notes: AvoirFacture[];
};

/** Lue par la plateforme : solde converti par le serveur, s'il reste à payer. */
export type FactureARegler = FactureComplete & {
  settlement: {
    currency: Currency;
    balance_minor: number;
    exchange_rate: TauxPlateforme;
  } | null;
};

export type TotalDevise = {
  currency: Currency;
  outstanding_minor: number;
  overdue_minor: number;
};

/** Encaissé depuis le début du mois, dans la devise reçue. */
export type EncaisseDevise = { currency: Currency; amount_minor: number };

export type TauxPlateforme = {
  id: string;
  rate: string;
  effective_at: string;
  source: string;
};

export type ModeReglement =
  | "transfer"
  | "mobile_money"
  | "card"
  | "cash"
  | "other";

export type StatutAcces =
  | "requested"
  | "active"
  | "refused"
  | "revoked"
  | "expired";

export type AccesSupport = {
  id: string;
  tenant: { id: string; name: string };
  agent: { user_id: string; label: string };
  ticket: string;
  reason: string;
  duration_minutes: number;
  status: StatutAcces;
  requested_at: string;
  request_expires_at: string;
  decided_by: { user_id: string; label: string } | null;
  decided_at: string | null;
  decision_note: string | null;
  starts_at: string | null;
  expires_at: string | null;
  revoked_at: string | null;
  revoked_by_platform: boolean;
  revocation_reason: string | null;
  use_count: number;
  last_used_at: string | null;
  /** Côté plateforme : demande faite par l'utilisateur connecté. */
  mine?: boolean;
};

type Apparence = { libelle: string; ton?: StatusTone; icone?: LucideIcon };

export const RYTHMES: Record<Rythme, { libelle: string; parPeriode: string }> = {
  monthly: { libelle: "Mensuel", parPeriode: "par mois" },
  quarterly: { libelle: "Trimestriel", parPeriode: "par trimestre" },
  yearly: { libelle: "Annuel", parPeriode: "par an" },
};

/** Un état normal n'a ni icône ni couleur (direction artistique § 7). */
export const STATUTS_ABONNEMENT: Record<StatutAbonnement, Apparence> = {
  trial: { libelle: "Essai", ton: "info", icone: Clock },
  active: { libelle: "Actif" },
  past_due: { libelle: "En retard", ton: "warning", icone: CircleAlert },
  suspended: { libelle: "Suspendu", ton: "danger", icone: CirclePause },
  cancelled: { libelle: "Résilié" },
  expired: { libelle: "Expiré" },
};

export function apparenceFacture(
  facture: Pick<FacturePlateforme, "status" | "overdue">,
): Apparence {
  if (facture.overdue) {
    return { libelle: "En retard", ton: "warning", icone: CircleAlert };
  }
  return {
    issued: { libelle: "À régler" },
    partially_paid: { libelle: "Réglée en partie" },
    paid: { libelle: "Réglée" },
    void: { libelle: "Annulée" },
  }[facture.status];
}

export const STATUTS_ACCES: Record<StatutAcces, Apparence> = {
  requested: { libelle: "En attente de l'école", ton: "warning", icone: Clock },
  active: { libelle: "En cours", ton: "success", icone: CircleCheck },
  refused: { libelle: "Refusé", ton: "danger", icone: Ban },
  revoked: { libelle: "Révoqué" },
  expired: { libelle: "Terminé" },
};

export const MODES_REGLEMENT: Record<ModeReglement, string> = {
  transfer: "Virement",
  mobile_money: "Mobile money",
  card: "Carte",
  cash: "Espèces",
  other: "Autre",
};

const EVENEMENTS: Record<string, string> = {
  created: "Souscription",
  activated: "Essai converti",
  renewed: "Nouvelle période",
  plan_changed: "Changement d'offre",
  modules_changed: "Modules modifiés",
  past_due: "Retard de paiement",
  regularized: "Régularisation",
  suspended: "Suspension",
  reactivated: "Réactivation",
  cancellation_requested: "Résiliation programmée",
  cancellation_withdrawn: "Résiliation annulée",
  cancelled: "Résiliation",
  expired: "Fin de l'abonnement",
};

export function libelleEvenement(type: string): string {
  return EVENEMENTS[type] ?? type;
}

/** « 100,00 USD par mois », ou « Gratuite ». */
export function formatPrix(
  prix: Pick<Offre, "price_minor" | "currency" | "billing_interval">,
): string {
  return prix.price_minor === 0
    ? "Gratuite"
    : `${formatMontant(prix.price_minor, prix.currency)} ${RYTHMES[prix.billing_interval].parPeriode}`;
}

/** « 60 minutes », « 2 heures », « 1 h 30 ». */
export function formatDuree(minutes: number): string {
  if (minutes < 60) return `${minutes} minutes`;
  const heures = Math.floor(minutes / 60);
  const reste = minutes % 60;
  if (reste > 0) return `${heures} h ${String(reste).padStart(2, "0")}`;
  return heures === 1 ? "1 heure" : `${heures} heures`;
}

export function pluriel(
  nombre: number,
  singulier: string,
  forme: string,
): string {
  return `${nombre} ${nombre > 1 ? forme : singulier}`;
}
