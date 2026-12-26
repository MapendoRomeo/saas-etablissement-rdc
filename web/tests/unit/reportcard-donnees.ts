/** Réponses d'API d'essai pour les écrans de bulletins. */

import type {
  Bulletin,
  Controles,
  DetailBulletin,
  Modele,
} from "@/features/reportcard/types";

export const CLASSE = { id: "c-1", display_name: "1re Électronique A" };
export const SEMESTRE = { id: "s-1", name: "Semestre 1" };

export const ANNEE = {
  id: "a-2026",
  name: "2026-2027",
  periods: [
    { ...SEMESTRE, parent_period_id: null, status: "closed" },
    { id: "p-1", name: "Période 1", parent_period_id: "s-1", status: "closed" },
    { id: "s-2", name: "Semestre 2", parent_period_id: null, status: "open" },
  ],
};

export function bulletin(partiel: Partial<Bulletin> = {}): Bulletin {
  return {
    id: "b-1",
    number: "BUL-2026-00001",
    type: "semester",
    revision: 1,
    status: "generated",
    supersedes_id: null,
    amendment_reason: null,
    published_id: null,
    enrollment_id: "i-1",
    student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
    class: CLASSE,
    period: SEMESTRE,
    year: { id: "a-2026", name: "2026-2027" },
    percentage: "73.85",
    rank: 1,
    class_size: 2,
    decision: "Satisfaisant",
    conduct: null,
    application: null,
    missing_marks: 0,
    ungraded_subjects: 0,
    generated_at: "2026-12-20T10:00:00Z",
    reviewed_at: null,
    published_at: null,
    version: 3,
    ...partiel,
  };
}

export const MBUYI = bulletin({
  id: "b-2",
  number: "BUL-2026-00002",
  enrollment_id: "i-2",
  student: { id: "e-2", matricule: "ELV-2", display_name: "Mbuyi Benoît" },
  percentage: "61.2",
  rank: 2,
});

export function controles(partiel: Partial<Controles> = {}): Controles {
  return {
    type: "semester",
    can_generate: true,
    can_publish: true,
    period_open: false,
    blocking: [],
    warnings: [],
    summary: {
      student_count: 2,
      subject_count: 2,
      with_result: 2,
      generated: 0,
      reviewed: 0,
      published: 0,
    },
    ...partiel,
  };
}

const AUCUNE_ACTION = {
  appraise: false,
  review: false,
  publish: false,
  amend: false,
};

export function detail(
  partiel: Partial<DetailBulletin> = {},
  actions: Partial<DetailBulletin["actions"]> = {},
): DetailBulletin {
  const base = bulletin(partiel);
  return {
    ...base,
    checksum: "a".repeat(64),
    checksum_valid: true,
    versions: [
      {
        id: base.id,
        number: base.number,
        revision: base.revision,
        status: base.status,
        amendment_reason: base.amendment_reason,
        generated_at: base.generated_at,
        published_at: base.published_at,
      },
    ],
    actions: { ...AUCUNE_ACTION, ...actions },
    snapshot: {
      format_code: "RDC-REF-V1",
      template_version: 1,
      type: "semester",
      number: base.number,
      revision: base.revision,
      amendment: null,
      ministry: "Ministère d'essai",
      school: {
        name: "Institut Lumière",
        code: "ESSAI-1",
        approval_number: null,
        education_province: "Province d'essai",
        district: null,
        commune: null,
        address: null,
        phone: null,
        email: null,
      },
      year: base.year,
      period: { ...SEMESTRE, start_date: "2026-09-07", end_date: "2027-01-30" },
      class: {
        ...CLASSE,
        level: "Enseignement secondaire",
        grade: "1re année",
        section: "Électronique",
        homeroom_teacher: "Ngoy Henri",
      },
      class_size: 2,
      student: {
        ...base.student,
        permit_number: null,
        gender: "F",
        birth_date: "2012-03-14",
        birth_place: "Goma",
      },
      blocks: [
        {
          period: SEMESTRE,
          columns: [
            {
              kind: "continuous",
              label: "TJ1",
              category: "Travaux journaliers",
              category_id: "cat-1",
              period_id: "p-1",
            },
            {
              kind: "exam",
              label: "Examen",
              category: "Examen",
              category_id: "cat-2",
              period_id: null,
            },
          ],
          subjects: [
            {
              class_subject_id: "k-1",
              name: "Mathématiques",
              is_optional: false,
              coefficient: "2",
              cells: [
                { score: "8", max: "10", counted: true, missing: 0 },
                { score: "14.155", max: "20", counted: true, missing: 0 },
              ],
              result: {
                total: "22.155",
                max: "30",
                percentage: "73.85",
                weighted_points: "44.31",
                weighted_max: "60",
                rank: 1,
                appreciation: null,
              },
              missing_marks: 0,
            },
            {
              class_subject_id: "k-2",
              name: "Informatique",
              is_optional: true,
              coefficient: "1.5",
              cells: [null, null],
              result: null,
              missing_marks: 0,
            },
          ],
          total: { points: "44.31", max: "60", percentage: "73.85" },
        },
      ],
      result: {
        points: "44.31",
        max: "60",
        percentage: "73.85",
        rank: 1,
        ranked_count: 2,
        appreciation: null,
        subject_count: 2,
        missing_marks: 0,
        ungraded_subjects: 1,
      },
      annual: null,
      rules: {
        formula: "Σ(total × coefficient) ÷ Σ(maximum × coefficient) × 100",
        show_rank: true,
      },
      decision: {
        rule: {
          name: "Règle d'essai",
          pass_percentage: "55",
          conditions: {},
          labels: { passed: "Satisfaisant", failed: "Insuffisant" },
        },
        outcome: "passed",
        label: "Satisfaisant",
        failed_subjects: 0,
      },
      attendance: { absent: 1, justified: 3, late: 2, calls: 80 },
      conduct: null,
      application: null,
      signatures: [
        { title: "Le Titulaire", name: "Ngoy Henri" },
        { title: "Le Préfet", name: null },
      ],
      footer_note: null,
      issued_on: "2026-12-20",
    },
    ...("snapshot" in partiel ? { snapshot: partiel.snapshot! } : {}),
    ...("versions" in partiel ? { versions: partiel.versions! } : {}),
    ...("checksum_valid" in partiel
      ? { checksum_valid: partiel.checksum_valid! }
      : {}),
  };
}

export function modele(partiel: Partial<Modele> = {}): Modele {
  return {
    id: "m-1",
    format_code: "RDC-REF-V1",
    name: "Bulletin de référence RDC",
    template_version: 1,
    annual_aggregation: "annual_weighted_percentage",
    settings: {
      ministry: "Ministère d'essai",
      head_title: "Le Préfet",
      head_name: null,
      parent_signature: false,
      show_rank: true,
      show_interim_decision: true,
      conduct_scale: [],
      application_scale: [],
      footer_note: null,
      ungraded_subjects: "exclude",
      annual_landscape: false,
      verification_code: true,
      student_photo: false,
    },
    used_at: null,
    version: 4,
    ...partiel,
  };
}
