/** Données d'API des tests du module Évaluations. */

import type {
  Cours,
  DetailCours,
  Evaluation,
  GrilleApi,
  NoteEleve,
  Resultats,
} from "@/features/assessment/types";

export const EVALUATION: Evaluation = {
  id: "ev-1",
  title: "Interrogation 1",
  class_subject_id: "co-1",
  class: { id: "cl-1", display_name: "1re Électronique A" },
  subject: { id: "ma-1", name: "Mathématiques" },
  period: { id: "p-1", name: "Période 1", status: "open" },
  category: { id: "ca-1", name: "Travaux journaliers", kind: "continuous" },
  evaluation_date: "2026-10-05",
  max_score: "20.00",
  weight: "1.00",
  status: "open",
  published_at: null,
  // Sans effet tant qu'elle n'est pas publiée.
  visible_to_families: true,
  hidden_reason: null,
  entered_count: 1,
  absent_count: 0,
  missing_count: 2,
  student_count: 3,
  editable: true,
  version: 1,
};

export function note(
  rang: number,
  nom: string,
  partiel: Partial<NoteEleve> = {},
): NoteEleve {
  return {
    enrollment_id: `in-${rang}`,
    student: {
      id: `el-${rang}`,
      matricule: `ELV-2026-0000${rang}`,
      display_name: nom,
    },
    mark_id: null,
    score: null,
    is_absent: false,
    comment: null,
    status: "draft",
    version: null,
    updated_at: null,
    enrolled: true,
    joined_after: false,
    remedial_closed_at: null,
    ...partiel,
  };
}

export function grille(partiel: Partial<GrilleApi> = {}): GrilleApi {
  return {
    evaluation: EVALUATION,
    editable: true,
    lock_reason: null,
    can_correct: false,
    marks: [
      note(1, "Ilunga Chantal", { mark_id: "n-1", score: "12.50", version: 3 }),
      note(2, "Kabila Aline"),
      note(3, "Mbuyi Benoît"),
    ],
    ...partiel,
  };
}

export const COURS: Cours = {
  class_subject_id: "co-1",
  class: { id: "cl-1", display_name: "1re Électronique A" },
  subject: { id: "ma-1", name: "Mathématiques" },
  coefficient: "2.00",
  is_optional: false,
  teacher: { id: "en-1", display_name: "Kalala Grâce" },
  student_count: 3,
  can_create: true,
};

export const DETAIL_COURS: DetailCours = {
  ...COURS,
  scheme: {
    id: "ba-1",
    pass_threshold: "50.00",
    remedial_enabled: false,
    categories: [
      {
        id: "ca-1",
        code: "TJ",
        name: "Travaux journaliers",
        kind: "continuous",
        max_score: "10.00",
        period_maxima: [],
      },
      {
        id: "ca-2",
        code: "EXAM",
        name: "Examen",
        kind: "exam",
        max_score: "20.00",
        period_maxima: [],
      },
    ],
  },
  periods: [
    {
      id: "s-1",
      name: "Semestre 1",
      status: "open",
      parent_period_id: null,
      start_date: "2026-09-07",
      end_date: "2027-01-30",
      open: true,
    },
    {
      id: "p-1",
      name: "Période 1",
      status: "open",
      parent_period_id: "s-1",
      start_date: "2026-09-07",
      end_date: "2027-01-30",
      open: true,
    },
  ],
};

const cellule = (
  cours: string,
  total: string | null,
  autres: Partial<Resultats["students"][number]["results"][number]> = {},
) => ({
  class_subject_id: cours,
  total,
  max_total: total === null ? null : "20",
  percentage: total === null ? null : String(Number(total) * 5),
  passed: total === null ? null : Number(total) >= 10,
  rank: null,
  missing_marks: 0,
  absences: 0,
  categories:
    total === null
      ? null
      : [
          {
            category_id: "ca-1",
            code: "TJ",
            name: "Travaux journaliers",
            kind: "continuous" as const,
            period_id: "p-1",
            score: total,
            max_score: "20.00",
            counted: true,
            evaluation_count: 1,
            missing: 0,
            absences: 0,
          },
        ],
  ...autres,
});

const STATS = {
  count: 2,
  average: "55.0",
  min: "30.0",
  max: "80.0",
  passed: 1,
  distribution: [
    { from: "0", to: "50", label: null, count: 1 },
    { from: "50", to: "100", label: null, count: 1 },
  ],
};

export const RESULTATS: Resultats = {
  class: { id: "cl-1", display_name: "1re Électronique A" },
  period: {
    id: "p-1",
    name: "Période 1",
    status: "open",
    period_type: "term",
  },
  periods: [
    { id: "s-1", name: "Semestre 1" },
    { id: "p-1", name: "Période 1" },
  ],
  computed_at: "2026-10-20T08:00:00Z",
  stale: false,
  full_class: true,
  student_count: 2,
  ranked_count: 2,
  missing_marks: 1,
  stats: { ...STATS, average: "51.9", min: "30.0", max: "73.9", passed: null },
  courses: [
    {
      class_subject_id: "co-1",
      subject: { id: "ma-1", name: "Mathématiques" },
      coefficient: "2.00",
      is_optional: false,
      teacher: { id: "en-1", display_name: "Kalala Grâce" },
      pass_threshold: "50.00",
      published_count: 1,
      pending_count: 0,
      warnings: [],
      stats: STATS,
    },
    {
      class_subject_id: "co-2",
      subject: { id: "ma-2", name: "Informatique" },
      coefficient: "1.50",
      is_optional: true,
      teacher: null,
      pass_threshold: "50.00",
      published_count: 1,
      pending_count: 2,
      warnings: ["PENDING_EVALUATIONS"],
      stats: null,
    },
  ],
  students: [
    {
      enrollment_id: "in-1",
      student: {
        id: "el-1",
        matricule: "ELV-2026-00001",
        display_name: "Ilunga Chantal",
      },
      percentage: "30.0",
      weighted_points: "12.00",
      weighted_max: "40",
      rank: 2,
      missing_marks: 1,
      courses_without_result: 1,
      results: [
        cellule("co-1", "6.00"),
        cellule("co-2", null, { missing_marks: 1 }),
      ],
    },
    {
      enrollment_id: "in-2",
      student: {
        id: "el-2",
        matricule: "ELV-2026-00002",
        display_name: "Kabila Aline",
      },
      percentage: "73.9",
      weighted_points: "66.50",
      weighted_max: "90",
      rank: 1,
      missing_marks: 0,
      courses_without_result: 0,
      results: [cellule("co-1", "16.00"), cellule("co-2", "15.00")],
    },
  ],
};
