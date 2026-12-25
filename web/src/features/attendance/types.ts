/** Formes de l'API `/attendance` (contrats-modules.md § 4.6). */

export type StatutPresence = "present" | "absent" | "absent_justified" | "late";
export type EtatFeuille = "open" | "submitted" | "locked";

export type RefEleve = { id: string; matricule: string; display_name: string };
export type RefClasse = { id: string; display_name: string };
export type Auteur = { user_id: string; label: string };

type Seance = {
  session_type: "daily" | "half_day" | "course";
  half_day: "morning" | "afternoon" | null;
  slot_label: string | null;
  subject_name: string | null;
};

export type ResumeFeuille = Seance & {
  id: string;
  status: EtatFeuille;
  present: number;
  /** Toutes les absences ; `justified` en est la part justifiée. */
  absent: number;
  justified: number;
  late: number;
  submitted_at: string | null;
};

export type ClasseDuJour = {
  class: RefClasse;
  student_count: number;
  can_record: boolean;
  session: ResumeFeuille | null;
  sessions: ResumeFeuille[];
};

export type Journee = { date: string; today: string; classes: ClasseDuJour[] };

export type FeuillePassee = ResumeFeuille & {
  class: RefClasse;
  date: string;
  taken_by: Auteur | null;
};

export type LigneFeuille = {
  enrollment_id: string;
  student: RefEleve;
  status: StatutPresence | null;
  minutes_late: number | null;
  note: string | null;
  version: number | null;
  expected: boolean;
  recorded_by: Auteur | null;
  recorded_at: string | null;
};

export type Feuille = Seance & {
  id: string;
  class: RefClasse;
  date: string;
  status: EtatFeuille;
  version: number;
  taken_by: Auteur | null;
  submitted_at: string | null;
  locked_at: string | null;
  editable: boolean;
  lockable: boolean;
  records: LigneFeuille[];
};

/** Valeur du serveur jointe à un refus `VERSION_CONFLICT`. */
export type Conflit = {
  enrollment_id: string;
  status: StatutPresence;
  minutes_late: number | null;
  note: string | null;
  version: number;
  updated_by: Auteur | null;
  updated_at: string;
};

/** `absent` exclut ici les absences justifiées, comptées à part. */
export type Bilan = {
  present: number;
  absent: number;
  justified: number;
  late: number;
  total: number;
  /** Pourcentage « 92.50 » ; nul sans appel validé. */
  rate: string | null;
};

export type HistoriqueEleve = {
  student: RefEleve;
  from: string;
  to: string;
  summary: Bilan;
  records: (Seance & {
    session_id: string;
    date: string;
    class: RefClasse;
    status: StatutPresence;
    minutes_late: number | null;
    note: string | null;
  })[];
};

export type AssiduiteClasse = {
  class: RefClasse;
  from: string;
  to: string;
  session_count: number;
  summary: Bilan;
  items: { enrollment_id: string; student: RefEleve; summary: Bilan }[];
};

export type Justificatif = {
  id: string;
  enrollment_id: string;
  student: RefEleve;
  class: RefClasse;
  start_date: string;
  end_date: string;
  reason: string;
  status: "pending" | "accepted" | "rejected";
  submitted_by: Auteur | null;
  created_at: string;
  reviewed_by: Auteur | null;
  reviewed_at: string | null;
  review_note: string | null;
  /** Absences que l'acceptation justifierait. */
  unjustified_count: number;
};
