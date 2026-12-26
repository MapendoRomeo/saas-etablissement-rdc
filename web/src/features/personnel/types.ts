/** Formes de l'API `/staff/*` lues par les écrans du personnel. */

import type { Currency } from "@/lib/format";

export type Reference = { id: string; display_name: string };
export type Matiere = { id: string; name: string };
export type Auteur = { user_id: string; label: string | null };

export type StatutEmploye =
  | "active"
  | "on_leave"
  | "suspended"
  | "terminated"
  | "archived";

export type TypeEnseignant = "fundamental" | "secondary" | "both";

export type EtatContrat =
  | "draft"
  | "upcoming"
  | "in_force"
  | "expired"
  | "suspended"
  | "ended";

export type LigneEmploye = {
  id: string;
  employee_number: string;
  display_name: string;
  function_title: string;
  hire_date: string;
  status: StatutEmploye;
  phone: string | null;
  has_account: boolean;
  teacher_id: string | null;
  /** Absent sans `contract.read`. */
  contract?: {
    id: string;
    contract_type: string;
    start_date: string;
    end_date: string | null;
    state: EtatContrat;
  } | null;
};

export type Montant = { amount_minor: number; currency: Currency };

export type Contrat = {
  id: string;
  employee_id: string;
  contract_type: { id: string; code: string; name: string };
  start_date: string;
  end_date: string | null;
  weekly_hours: string | null;
  status: string;
  state: EtatContrat;
  end_reason: string | null;
  created_by: Auteur;
  /** Les montants n'accompagnent la réponse qu'avec `salary.read`. */
  salary_visible: boolean;
  base_salary?: Montant;
  current_salary?: Montant & { effective_date: string };
  version: number;
};

export type TypeContrat = {
  id: string;
  code: string;
  name: string;
  description: string | null;
  active: boolean;
  version: number;
};

export type RevisionSalaire = {
  id: string | null;
  effective_date: string;
  salary: Montant;
  reason: string | null;
  approved_by: Auteur;
};

export type Employe = {
  id: string;
  employee_number: string;
  person: {
    id: string;
    last_name: string;
    middle_name: string | null;
    first_name: string;
  };
  display_name: string;
  /** État civil et motif : absents pour qui ne gère pas le personnel. */
  gender?: "M" | "F" | null;
  birth_date?: string | null;
  birth_place?: string | null;
  nationality?: string | null;
  address?: string | null;
  status_reason?: string | null;
  phone: string | null;
  email: string | null;
  function_title: string;
  hire_date: string;
  end_date: string | null;
  status: StatutEmploye;
  has_account: boolean;
  is_guardian: boolean;
  teacher: {
    id: string;
    code: string;
    teacher_type: TypeEnseignant;
    qualifications: string | null;
    status: string;
    version: number;
  } | null;
  /** Absent sans `user.read`. */
  account?: {
    user_id: string;
    email: string;
    status: string;
    active_sessions: number;
  } | null;
  /** Absent sans `contract.read`. */
  current_contract?: Contrat | null;
  version: number;
};

export type Compte = {
  user_id: string;
  email: string;
  roles: string[];
  linkable: boolean;
  linked_person: Reference | null;
};

export type Enseignant = {
  id: string;
  display_name: string;
  code: string;
  teacher_type: TypeEnseignant;
  qualifications: string | null;
  status: string;
  employee: {
    id: string;
    employee_number: string;
    status: StatutEmploye;
  } | null;
  has_account: boolean;
  assignable: boolean;
  course_count: number;
  homeroom_count: number;
  assigned_hours: string;
  contract_hours: string | null;
  /** Sur la fiche seulement, et absents sans `user.read`. */
  account?: Employe["account"];
  invitation?: { email: string; expires_at: string } | null;
  /** Sans fiche d'employé, et pour qui gère les enseignants. */
  contact?: {
    phone: string | null;
    email: string | null;
    address: string | null;
  };
  version: number;
};

/**
 * Quelqu'un tient un cours ou une classe à la place d'un autre, pour une période.
 * `subject` vide : c'est le titulaire de la classe qui est remplacé.
 */
export type Remplacement = {
  id: string;
  class: Reference;
  class_subject_id: string | null;
  subject: Matiere | null;
  replaced: Reference;
  substitute: Reference;
  start_date: string;
  end_date: string;
  state: "upcoming" | "current" | "past" | "cancelled";
  /** Dans la liste des remplacements, pour qui gère les affectations de la classe. */
  reason?: string;
};

/** Affectation qui prendra le relais à sa date. */
export type ChangementPrevu = {
  id: string;
  start_date: string;
  end_date: string | null;
  version: number;
  teacher: Reference;
};

export type Charge = {
  teacher: Reference & {
    code: string;
    teacher_type: TypeEnseignant;
    status: string;
    employee_id: string | null;
  };
  year: { id: string; name: string; status: string };
  assigned_hours: string;
  contract_hours: string | null;
  has_contract: boolean;
  difference_hours: string | null;
  balance: "unknown" | "under" | "balanced" | "over";
  /** Heures à l'emploi du temps, et celles attendues pour les mêmes cours. */
  planned_hours: string | null;
  planned_expected_hours: string | null;
  scheduled_slots: number;
  courses: {
    assignment_id: string;
    class: Reference;
    class_subject_id: string;
    subject: { id: string; name: string };
    weekly_hours: string | null;
    /** Heures propres à cette personne ; vide : celles du cours. */
    own_weekly_hours: string | null;
    /** Vide : la classe n'a pas d'emploi du temps. */
    planned_hours: string | null;
    scheduled_slots: number;
    start_date: string;
    end_date: string | null;
    status: "active" | "suspended" | "planned";
    version: number;
  }[];
  homerooms: {
    assignment_id: string;
    class: Reference;
    start_date: string;
    end_date: string | null;
    status: "active" | "planned";
    version: number;
  }[];
  /** En cours et à venir : il remplace, ou on le remplace. */
  replacements: (Remplacement & { role: "substitute" | "replaced" })[];
  hidden_courses: number;
  alerts: { code: string; message: string }[];
};

export type EffetsStatut = {
  from: StatutEmploye;
  to: StatutEmploye;
  courses: {
    assignment_id: string;
    class: Reference;
    subject: { id: string; name: string };
    effect: "suspended" | "ended" | "restored";
  }[];
  homerooms: { assignment_id: string; class: Reference }[];
  /** Remplacements que ce changement arrête. */
  replacements: Remplacement[];
  contract_count: number;
  contracts?: {
    id: string;
    contract_type: string;
    start_date: string;
    end_date: string | null;
    effect: "suspended" | "ended" | "restored";
  }[];
  account: {
    effect: "blocked" | "restorable" | "none";
    active_sessions: number;
    pending_invitations_sent?: number;
    is_family: boolean;
    can_keep_family_access: boolean;
    email?: string;
  } | null;
};

export type CoursAffecte = {
  class_subject_id: string;
  subject: { id: string; code: string; name: string };
  is_optional: boolean;
  weekly_hours: string | null;
  assignment: {
    id: string;
    status: "active" | "suspended";
    start_date: string;
    end_date: string | null;
    /** Heures propres à cette personne ; vide : celles du cours. */
    weekly_hours: string | null;
    version: number;
    teacher: Reference;
  } | null;
  next: ChangementPrevu | null;
  replacements: Remplacement[];
};

export type ClasseAffectations = {
  class: Reference;
  grade: { id: string; name: string };
  editable: boolean;
  homeroom: {
    id: string;
    start_date: string;
    end_date: string | null;
    version: number;
    teacher: Reference;
  } | null;
  homeroom_next: ChangementPrevu | null;
  homeroom_replacements: Remplacement[];
  courses: CoursAffecte[];
  unassigned_count: number;
};

export type VueAffectations = {
  year: { id: string; name: string; status: string };
  summary: {
    classes: number;
    courses: number;
    unassigned_courses: number;
    classes_without_homeroom: number;
  };
  items: ClasseAffectations[];
};

export type LigneAffectation = {
  id: string;
  class: Reference;
  teacher: Reference;
  subject?: { id: string; name: string };
  start_date: string;
  end_date: string | null;
  status:
    | "planned"
    | "active"
    | "suspended"
    | "replaced"
    | "ended"
    | "cancelled";
};

/** Ligne de l'historique d'un enseignant, toutes années comprises. */
export type LigneHistorique = {
  kind: "homeroom" | "course" | "substitute" | "replaced";
  id: string;
  year: { id: string; name: string };
  class: Reference;
  subject: Matiere | null;
  /** Personne remplacée, ou qui remplace. */
  other: Reference | null;
  start_date: string;
  end_date: string | null;
  status: LigneAffectation["status"] | "dated";
};

/** Personnes du même nom rendues avec `POSSIBLE_DUPLICATE`. */
export type Homonyme = {
  person: Reference;
  employee_id: string | null;
  teacher_id: string | null;
  profiles: string[];
};
