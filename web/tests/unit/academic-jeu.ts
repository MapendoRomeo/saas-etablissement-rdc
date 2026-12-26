/** Jeu de données des écrans de structure pédagogique (tests). */

import type { ReglesClasses } from "@/features/academic/nom-classe";
import type {
  Classe,
  Cours,
  Matiere,
  Offre,
  Structure,
} from "@/features/academic/types";

export const STRUCTURE: Structure = {
  levels: [
    {
      id: "n-1",
      code: "primaire",
      name: "Primaire",
      cycles: [
        {
          id: "cy-1",
          education_level_id: "n-1",
          code: "MOY",
          name: "Degré moyen",
          sequence: 1,
          active: true,
          version: 1,
          closed_years: [],
          grades: [
            {
              id: "g-3p",
              cycle_id: "cy-1",
              code: "3P",
              name: "3e primaire",
              sequence: 1,
              requires_section: false,
              active: true,
              version: 1,
              section_ids: [],
              class_count: 0,
              closed_years: [],
            },
          ],
        },
      ],
    },
    {
      id: "n-2",
      code: "secondaire",
      name: "Secondaire",
      cycles: [
        {
          id: "cy-2",
          education_level_id: "n-2",
          code: "HUM",
          name: "Humanités",
          sequence: 1,
          active: true,
          version: 1,
          closed_years: [],
          grades: [
            {
              id: "g-1h",
              cycle_id: "cy-2",
              code: "1H",
              name: "1re humanités",
              sequence: 1,
              requires_section: true,
              active: true,
              version: 3,
              section_ids: ["s-elec"],
              class_count: 2,
              closed_years: [],
            },
          ],
        },
      ],
    },
  ],
  sections: [
    {
      id: "s-elec",
      education_level_id: "n-2",
      code: "ELEC",
      name: "Électronique",
      sequence: 1,
      active: true,
      version: 1,
      grade_ids: ["g-1h"],
      class_count: 2,
      closed_years: [],
    },
  ],
};

/** Ce que rend l'API tant que l'école n'a rien réglé. */
export const REGLES: ReglesClasses = {
  name_parts: ["grade", "section", "parallel"],
  name_separator: "space",
  capacity_policy: "warn",
  version: 0,
};

export const CLASSE: Classe = {
  id: "c-1",
  display_name: "1re Électronique A",
  custom_name: false,
  academic_year_id: "a-2026",
  year: { id: "a-2026", name: "2026-2027", status: "active" },
  level_code: "secondaire",
  grade: { id: "g-1h", name: "1re humanités" },
  section: { id: "s-elec", name: "Électronique" },
  campus: null,
  several_campuses: false,
  parallel_code: "A",
  capacity: 40,
  status: "active",
  student_count: 28,
  course_count: 2,
  homeroom_teacher: { id: "t-1", display_name: "Kalala Grâce" },
  version: 4,
};

export const matiere = (
  id: string,
  code: string,
  name: string,
  autres: Partial<Matiere> = {},
): Matiere => ({
  id,
  code,
  name,
  default_coefficient: "1.00",
  weekly_hours: null,
  active: true,
  version: 1,
  offering_count: 0,
  closed_years: [],
  ...autres,
});

export const MATIERES = [
  matiere("m-fr", "FR", "Français"),
  matiere("m-math", "MATH", "Mathématiques", { default_coefficient: "2.00" }),
  matiere("m-mus", "MUS", "Musique"),
];

export const offre = (
  id: string,
  matiereId: string,
  coefficient: string,
  section: string | null = "s-elec",
): Offre => ({
  id,
  academic_year_id: "a-2026",
  grade_id: "g-1h",
  section_id: section,
  subject: {
    id: matiereId,
    code: matiereId,
    name: MATIERES.find((m) => m.id === matiereId)!.name,
  },
  coefficient,
  weekly_hours: "4.0",
  active: true,
  version: 1,
});

export const cours = (
  id: string,
  matiereId: string,
  autres: Partial<Cours> = {},
): Cours => ({
  id,
  class_id: "c-1",
  offering_id: `o-${matiereId}`,
  subject: {
    id: matiereId,
    code: matiereId,
    name: MATIERES.find((m) => m.id === matiereId)!.name,
  },
  is_optional: false,
  coefficient: "2.00",
  coefficient_override: null,
  offering_coefficient: "2.00",
  weekly_hours: "4.0",
  weekly_hours_override: null,
  active: true,
  teacher: null,
  evaluation_count: 0,
  planned_slots: 0,
  version: 1,
  ...autres,
});
