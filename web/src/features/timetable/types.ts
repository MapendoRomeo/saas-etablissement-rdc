/** Contrats de `/timetable` (docs/architecture/contrats-modules.md § 4.5). */

export type Reference = { id: string; display_name: string };
export type ReferenceNommee = { id: string; name: string };

export type Creneau = {
  id: string;
  education_level_id: string | null;
  /** Jour ISO : 1 = lundi. */
  day_of_week: number;
  start_time: string;
  end_time: string;
  label: string;
  sequence: number;
  active: boolean;
  version: number;
  /** Cité par un emploi du temps ou un appel, même anciens. */
  used?: boolean;
  /** Occupé par un cours en vigueur ou en préparation. */
  planned?: boolean;
};

export type Niveau = {
  id: string;
  code: string;
  name: string;
  has_own_schedule: boolean;
};

export type ListeCreneaux = { items: Creneau[]; levels: Niveau[] };

export type TypeSalle =
  | "classroom"
  | "laboratory"
  | "computer"
  | "workshop"
  | "sports"
  | "library"
  | "other";

export type Salle = {
  id: string;
  code: string;
  name: string;
  campus: ReferenceNommee | null;
  capacity: number | null;
  room_type: TypeSalle;
  active: boolean;
  planned_sessions: number;
  version: number;
};

export type ListeSalles = { items: Salle[]; campuses: ReferenceNommee[] };

export type CoursPlanifie = {
  id: string;
  slot_id: string;
  slot_label: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
  class_subject_id: string;
  subject: ReferenceNommee;
  class: Reference;
  /** Qui donne la séance la prochaine fois : le remplaçant, à ses dates. */
  teacher: Reference;
  /** Personne remplacée, jusqu'à cette date comprise. */
  replaces?: (Reference & { until: string }) | null;
  room: ReferenceNommee | null;
};

export type VolumeCours = {
  class_subject_id: string;
  subject: ReferenceNommee;
  is_optional: boolean;
  teacher: Reference | null;
  weekly_hours: string | null;
  planned_hours: string;
  planned_minutes: number;
  planned_sessions: number;
};

export type Conflit = {
  type: "teacher" | "room" | "class";
  blocking: boolean;
  message: string;
  entry_id: string;
  slot_id: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
};

export type Anomalie = { code: string; message: string; entry_ids: string[] };

/** Ce que l'école fait d'un cours qui dépasse ses heures prévues. */
export type ReglagesHoraires = {
  hours_policy: "warn" | "block";
  version: number;
};

/** Cours planifié au-delà de ses heures prévues. */
export type Depassement = {
  class_subject_id: string;
  subject: ReferenceNommee;
  planned_hours: string;
  weekly_hours: string;
  message: string;
};

type ResumeVersion = {
  revision: number;
  version: number;
  updated_at: string;
  published_at: string | null;
};

/** Forme commune à toutes les vues d'une semaine. */
export type VueSemaine = {
  status: "draft" | "published" | "archived" | null;
  published_at: string | null;
  slots: Creneau[];
  entries: CoursPlanifie[];
};

/** Période d'un emploi du temps ; `null` : il vaut pour toute l'année. */
export type PeriodeHoraire = ReferenceNommee & {
  start_date: string;
  end_date: string;
};

/** Où en est l'emploi du temps de l'année ou d'une période, pour une classe. */
export type Grille = {
  period: PeriodeHoraire | null;
  parent_id: string | null;
  closed: boolean;
  published: boolean;
  draft: boolean;
  /** En vigueur aujourd'hui. */
  in_force: boolean;
  /** Sans le sien, une période suit celui de son semestre ou de l'année. */
  follows: "parent" | "year" | null;
};

export type VueClasse = VueSemaine & {
  class: Reference;
  academic_year: ReferenceNommee;
  period: PeriodeHoraire | null;
  revision: number | null;
  version: number | null;
  /** Champs réservés à ceux qui élaborent l'emploi du temps. */
  draft?: ResumeVersion | null;
  published?: ResumeVersion | null;
  editable?: boolean;
  courses?: VolumeCours[];
  conflicts?: Conflit[];
  issues?: Anomalie[];
  /** L'année, puis chacune de ses périodes. */
  grids?: Grille[];
  /** Personnes prévenues, dans la réponse d'une publication. */
  notified?: { teachers: number; families: number };
};

export type VueRessource = VueSemaine & {
  academic_year: ReferenceNommee;
  planned_hours?: string;
  profile?: "teacher" | "student" | null;
  /** Cours de cet enseignant qu'un remplaçant assure en ce moment. */
  replaced_entries?: CoursPlanifie[];
  teacher?: Reference;
  room?: ReferenceNommee;
  class?: Reference;
};

export type ClasseSuivie = Reference & {
  level: string;
  published: {
    revision: number;
    published_at: string;
    period_name: string | null;
  } | null;
  draft: {
    revision: number;
    updated_at: string;
    period_name: string | null;
    conflict_count: number;
  } | null;
  expected_hours: string | null;
  planned_hours: string | null;
  courses_without_teacher: number | null;
  outdated: boolean;
};

export type VueEnsemble = {
  academic_year: ReferenceNommee & { status: string };
  can_manage: boolean;
  classes: ClasseSuivie[];
  teachers: (Reference & { planned_hours: string })[];
  rooms: (ReferenceNommee & { code: string })[];
};

/** Ressource déjà prise au même moment par une autre classe. */
type Occupation = { blocking: boolean; message: string; class: Reference };

export type OptionsCase = {
  slot: Creneau;
  current: CoursPlanifie | null;
  student_count: number;
  courses: (VolumeCours & { available: boolean; busy: Occupation | null })[];
  rooms: (ReferenceNommee & {
    code: string;
    capacity: number | null;
    available: boolean;
    busy: Occupation | null;
  })[];
};

export type Recapitulatif = {
  class: Reference;
  period: PeriodeHoraire | null;
  revision: number;
  version: number;
  published: { revision: number; published_at: string } | null;
  /** Celui que la classe suit encore pendant cette période. */
  followed: { revision: number; published_at: string } | null;
  ready: boolean;
  entry_count: number;
  conflicts: Conflit[];
  issues: Anomalie[];
  courses: VolumeCours[];
  /** Heures prévues dépassées ; `blocking` : l'école refuse alors de publier. */
  hours: { blocking: boolean; exceeded: Depassement[] };
  changes: {
    added: CoursPlanifie[];
    removed: CoursPlanifie[];
    modified: { before: CoursPlanifie; after: CoursPlanifie }[];
  };
  recipients: { teachers: number; families: number };
};

export type VersionPassee = {
  revision: number;
  period: ReferenceNommee | null;
  status: "draft" | "published" | "archived";
  published_at: string | null;
  published_by: { user_id: string; label: string | null } | null;
  updated_at: string;
  entry_count: number;
};
