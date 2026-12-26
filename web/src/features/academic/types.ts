/** Contrats de `/academics/*` (docs/architecture/contrats-modules.md § 4.2). */

export type CodeNiveau = "maternelle" | "primaire" | "secondaire";

export type Grade = {
  id: string;
  cycle_id: string;
  code: string;
  name: string;
  sequence: number;
  requires_section: boolean;
  active: boolean;
  version: number;
  section_ids: string[];
  /** Classes en cours ou en préparation. */
  class_count: number;
  /** Années clôturées qui s'en servent : un nouveau nom s'y lira aussi. */
  closed_years: string[];
};

export type Cycle = {
  id: string;
  education_level_id: string;
  code: string;
  name: string;
  sequence: number;
  active: boolean;
  version: number;
  closed_years: string[];
  grades: Grade[];
};

export type Niveau = {
  id: string;
  code: CodeNiveau;
  name: string;
  cycles: Cycle[];
};

export type Section = {
  id: string;
  education_level_id: string;
  code: string;
  name: string;
  sequence: number;
  active: boolean;
  version: number;
  grade_ids: string[];
  class_count: number;
  closed_years: string[];
};

export type Structure = { levels: Niveau[]; sections: Section[] };

export type Reference = { id: string; name: string };
export type ReferencePersonne = { id: string; display_name: string };

export type StatutClasse = "planned" | "active" | "locked" | "archived";

export type Classe = {
  id: string;
  display_name: string;
  /** Choisi à la main, et non composé selon le modèle de l'école. */
  custom_name: boolean;
  academic_year_id: string;
  year: { id: string; name: string; status: string };
  level_code: CodeNiveau;
  grade: Reference;
  section: Reference | null;
  campus: Reference | null;
  /** Sur un seul site, le nom du campus n'apprend rien. */
  several_campuses: boolean;
  parallel_code: string;
  capacity: number | null;
  status: StatutClasse;
  student_count: number;
  course_count: number;
  homeroom_teacher: ReferencePersonne | null;
  version: number;
};

export type EleveDeClasse = {
  enrollment_id: string;
  student: { id: string; matricule: string; display_name: string };
  gender: "M" | "F" | null;
  birth_date: string | null;
  enrollment_date: string;
};

export type Matiere = {
  id: string;
  code: string;
  name: string;
  default_coefficient: string;
  weekly_hours: string | null;
  active: boolean;
  version: number;
  offering_count: number;
  closed_years: string[];
};

export type Offre = {
  id: string;
  academic_year_id: string;
  grade_id: string;
  section_id: string | null;
  subject: { id: string; code: string; name: string };
  coefficient: string;
  weekly_hours: string | null;
  active: boolean;
  version: number;
};

export type Cours = {
  id: string;
  class_id: string;
  offering_id: string;
  subject: { id: string; code: string; name: string };
  is_optional: boolean;
  coefficient: string;
  coefficient_override: string | null;
  offering_coefficient: string;
  weekly_hours: string | null;
  weekly_hours_override: string | null;
  active: boolean;
  teacher: ReferencePersonne | null;
  evaluation_count: number;
  planned_slots: number;
  version: number;
};

export type Liste<T> = { items: T[] };

export const NOMS_NIVEAUX: Record<CodeNiveau, string> = {
  maternelle: "Maternelle",
  primaire: "Primaire",
  secondaire: "Secondaire",
};

export const STATUTS_CLASSE: Record<StatutClasse, string> = {
  planned: "En préparation",
  active: "Ouverte",
  locked: "Verrouillée",
  archived: "Archivée",
};

/** Grades dans l'ordre de la scolarité, avec leur niveau. */
export function gradesDe(
  structure: Structure,
): (Grade & { niveau: CodeNiveau; ouvert: boolean })[] {
  return structure.levels.flatMap((niveau) =>
    niveau.cycles.flatMap((cycle) =>
      cycle.grades.map((grade) => ({
        ...grade,
        niveau: niveau.code,
        ouvert: cycle.active && grade.active,
      })),
    ),
  );
}

/** « 1 classe », « 3 classes » ; pluriel en « s » sauf mention contraire. */
export function compter(
  nombre: number,
  singulier: string,
  pluriel = `${singulier}s`,
): string {
  const valeur = new Intl.NumberFormat("fr-FR").format(nombre);
  return `${valeur} ${nombre > 1 ? pluriel : singulier}`;
}
