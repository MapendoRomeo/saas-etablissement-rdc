/** Formes de l'API élèves, familles et inscriptions (contrats § 4.3). */

export type PersonRef = {
  id: string;
  last_name: string;
  middle_name: string | null;
  first_name: string;
  display_name: string;
};

/** `id` est l'identifiant de l'élève. */
export type StudentRef = PersonRef & { matricule: string };

export type ClassRef = { id: string; display_name: string };

export type StatutEleve = "active" | "inactive" | "archived";

export type Genre = "M" | "F";

export type LigneEleve = StudentRef & {
  gender: Genre | null;
  birth_date: string | null;
  status: StatutEleve;
  class: ClassRef | null;
  enrollment_id: string | null;
  /** Préinscription de l'année, à confirmer. */
  draft_enrollment?: { id: string; class: ClassRef } | null;
  category: { id: string; name: string } | null;
  /** Change avec la photo ; `null` sans photo. */
  photo_version?: string | null;
};

export type StatutInscription =
  | "draft"
  | "active"
  | "transferred"
  | "withdrawn"
  | "completed"
  | "archived";

export type Affectation = {
  class: ClassRef;
  start_date: string;
  end_date: string | null;
  reason: string | null;
  changed_by: { user_id: string; label: string | null } | null;
};

export type Inscription = {
  id: string;
  number: string;
  academic_year: { id: string; name: string; status: string };
  class: ClassRef;
  enrollment_date: string;
  status: StatutInscription;
  exit_date: string | null;
  exit_reason: string | null;
  version: number;
};

export type InscriptionAvecHistorique = Inscription & {
  class_history: Affectation[];
};

export type LigneInscription = Inscription & {
  student: StudentRef;
  gender: Genre | null;
  birth_date: string | null;
};

export type Relation =
  | "father"
  | "mother"
  | "guardian"
  | "grandparent"
  | "sibling"
  | "uncle_aunt"
  | "other";

/** Accès d'un tuteur ou d'un élève à l'application. */
export type Compte = {
  status: "none" | "invited" | "active";
  email: string | null;
  expires_at: string | null;
};

/** Tuteur vu depuis la fiche d'un élève. */
export type LienTuteur = {
  link_id: string;
  guardian_id: string;
  person: PersonRef;
  phone: string | null;
  email: string | null;
  occupation: string | null;
  relationship_type: Relation;
  is_primary: boolean;
  is_legal: boolean;
  verified: boolean;
  verified_at: string | null;
  account_email: string | null;
  account: Compte;
};

export type Enfant = {
  link_id: string;
  student: StudentRef;
  student_status: StatutEleve;
  class: ClassRef | null;
  relationship_type: Relation;
  is_primary: boolean;
  is_legal: boolean;
  verified: boolean;
};

/** Fiche d'un tuteur, avec ses enfants. */
export type Tuteur = {
  id: string;
  person: PersonRef;
  gender: Genre | null;
  phone: string | null;
  email: string | null;
  address: string | null;
  occupation: string | null;
  status: string;
  account: Compte;
  children: Enfant[];
  version: number;
};

export type Eleve = StudentRef & {
  person_id: string;
  gender: Genre | null;
  birth_date: string | null;
  birth_place: string | null;
  nationality: string | null;
  phone: string | null;
  email: string | null;
  address: string | null;
  permit_number: string | null;
  category: { id: string; name: string } | null;
  admission_date: string;
  notes: string | null;
  /** `null` sans le droit de modifier l'élève. */
  account: Compte | null;
  status: StatutEleve;
  archived_at: string | null;
  archive_reason: string | null;
  /** Change avec la photo ; `null` sans photo. */
  photo_version?: string | null;
  version: number;
  current_enrollment: InscriptionAvecHistorique | null;
  enrollments: InscriptionAvecHistorique[];
  guardians: LienTuteur[];
  /** Faux : l'utilisateur n'a pas le droit de lire les tuteurs. */
  guardians_visible: boolean;
};

export type Sante = {
  student_id: string;
  blood_type: string | null;
  allergies: string | null;
  conditions: string | null;
  emergency_contact_name: string | null;
  emergency_contact_phone: string | null;
  consent_at: string | null;
  updated_at: string | null;
  updated_by: { user_id: string; label: string | null } | null;
  version: number;
};

export type Classe = {
  id: string;
  display_name: string;
  capacity: number | null;
  student_count: number;
  status: string;
};

export type Categorie = {
  id: string;
  code: string;
  name: string;
  active: boolean;
};

/** Deux fiches qui se ressemblent, avec ce qui les rapproche. */
export type PaireDoublon = {
  students: [LigneEleve, LigneEleve];
  reasons: string[];
  /** Renseignés si l'école a dit que ce sont deux élèves. */
  dismissed_at: string | null;
  dismissed_by: string | null;
};

/** Contenu de `data` d'un `409 POSSIBLE_DUPLICATE`. */
export type DoublonsProbables = {
  duplicates: (LigneEleve & { reasons?: string[] })[];
  /** Fiches semblables au-delà des premières, montrées dans « Doublons possibles ». */
  more_count?: number;
  outside_scope_count?: number;
  guardian_duplicates: { index: number; matches: Tuteur[] }[];
};

export type FraisApplicable = {
  id: string;
  code: string;
  name: string;
  fee_type: string;
  amount: { amount_minor: number; currency: "USD" | "CDF" };
  mandatory: boolean;
};
