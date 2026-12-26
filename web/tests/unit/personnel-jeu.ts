/** Réponses d'API du personnel, partagées par les tests de ses écrans. */

import type {
  Charge,
  Contrat,
  EffetsStatut,
  Employe,
  Enseignant,
  LigneEmploye,
  Remplacement,
  VueAffectations,
} from "@/features/personnel/types";

export const enPage = <T>(items: T[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

export const LIGNE: LigneEmploye = {
  id: "e-1",
  employee_number: "EMP-00001",
  display_name: "Kalala Grâce",
  function_title: "Enseignante",
  hire_date: "2024-09-02",
  status: "active",
  phone: "+243 810 000 001",
  has_account: true,
  teacher_id: "t-1",
  contract: {
    id: "c-1",
    contract_type: "CDD",
    start_date: "2025-09-01",
    end_date: "2027-06-30",
    state: "in_force",
  },
};

export const CONTRAT: Contrat = {
  id: "c-1",
  employee_id: "e-1",
  contract_type: { id: "ct-1", code: "CDI", name: "Durée indéterminée" },
  start_date: "2025-09-01",
  end_date: null,
  weekly_hours: "20.0",
  status: "active",
  state: "in_force",
  end_reason: null,
  created_by: { user_id: "u-1", label: "Jean Mukendi" },
  salary_visible: true,
  base_salary: { amount_minor: 45_000, currency: "USD" },
  current_salary: {
    amount_minor: 52_050,
    currency: "USD",
    effective_date: "2026-10-01",
  },
  version: 2,
};

export const EMPLOYE: Employe = {
  id: "e-1",
  employee_number: "EMP-00001",
  person: {
    id: "p-1",
    last_name: "Kalala",
    middle_name: null,
    first_name: "Grâce",
  },
  display_name: "Kalala Grâce",
  gender: "F",
  birth_date: "1990-04-12",
  birth_place: "Likasi",
  nationality: "Congolaise",
  phone: "+243 810 000 001",
  email: null,
  address: null,
  function_title: "Enseignante",
  hire_date: "2024-09-02",
  end_date: null,
  status: "active",
  status_reason: null,
  has_account: true,
  is_guardian: false,
  teacher: {
    id: "t-1",
    code: "EMP-00001",
    teacher_type: "secondary",
    qualifications: null,
    status: "active",
    version: 1,
  },
  account: {
    user_id: "u-9",
    email: "grace@ecole.test",
    status: "active",
    active_sessions: 2,
  },
  version: 7,
};

export const enseignant = (
  id: string,
  nom: string,
  partiel: Partial<Enseignant> = {},
): Enseignant => ({
  id,
  display_name: nom,
  code: id.toUpperCase(),
  teacher_type: "secondary",
  qualifications: null,
  status: "active",
  employee: { id: `e-${id}`, employee_number: "EMP-00009", status: "active" },
  has_account: true,
  assignable: true,
  course_count: 2,
  homeroom_count: 0,
  assigned_hours: "8.0",
  contract_hours: "20.0",
  version: 1,
  ...partiel,
});

/** Joël tient les mathématiques de Grâce pendant quelques jours. */
export const REMPLACEMENT: Remplacement = {
  id: "r-1",
  class: { id: "cl-a", display_name: "1re Électronique A" },
  class_subject_id: "cs-math",
  subject: { id: "s-1", name: "Mathématiques" },
  replaced: { id: "t-1", display_name: "Kalala Grâce" },
  substitute: { id: "t-3", display_name: "Mwamba Joël" },
  start_date: "2026-11-02",
  end_date: "2026-11-13",
  state: "current",
};

export const CHARGE: Charge = {
  teacher: {
    id: "t-1",
    display_name: "Kalala Grâce",
    code: "EMP-00001",
    teacher_type: "secondary",
    status: "active",
    employee_id: "e-1",
  },
  year: { id: "a-2026", name: "2026-2027", status: "active" },
  assigned_hours: "22.5",
  contract_hours: "20.0",
  has_contract: true,
  difference_hours: "2.5",
  balance: "over",
  planned_hours: "3",
  planned_expected_hours: "4.0",
  scheduled_slots: 4,
  courses: [
    {
      assignment_id: "ta-1",
      class: { id: "cl-a", display_name: "1re Électronique A" },
      class_subject_id: "cs-1",
      subject: { id: "s-1", name: "Mathématiques" },
      weekly_hours: "4.0",
      own_weekly_hours: null,
      planned_hours: "3",
      scheduled_slots: 4,
      start_date: "2026-09-07",
      end_date: null,
      status: "active",
      version: 1,
    },
  ],
  homerooms: [],
  replacements: [],
  hidden_courses: 0,
  alerts: [{ code: "OVERLOAD", message: "22,5 h confiées pour 20 h au contrat." }],
};

export const EFFETS: EffetsStatut = {
  from: "active",
  to: "suspended",
  courses: [
    {
      assignment_id: "ta-1",
      class: { id: "cl-a", display_name: "1re Électronique A" },
      subject: { id: "s-1", name: "Mathématiques" },
      effect: "suspended",
    },
  ],
  homerooms: [
    {
      assignment_id: "h-1",
      class: { id: "cl-b", display_name: "1re Électronique B" },
    },
  ],
  replacements: [],
  contract_count: 1,
  contracts: [
    {
      id: "c-1",
      contract_type: "Durée indéterminée",
      start_date: "2025-09-01",
      end_date: null,
      effect: "suspended",
    },
  ],
  account: {
    effect: "blocked",
    active_sessions: 2,
    pending_invitations_sent: 1,
    is_family: false,
    can_keep_family_access: false,
    email: "grace@ecole.test",
  },
};

export const VUE: VueAffectations = {
  year: { id: "a-2026", name: "2026-2027", status: "active" },
  summary: {
    classes: 2,
    courses: 3,
    unassigned_courses: 2,
    classes_without_homeroom: 1,
  },
  items: [
    {
      class: { id: "cl-a", display_name: "1re Électronique A" },
      grade: { id: "g-1", name: "1re année" },
      editable: true,
      homeroom: null,
      homeroom_next: null,
      homeroom_replacements: [],
      courses: [
        {
          class_subject_id: "cs-math",
          subject: { id: "s-1", code: "MATH", name: "Mathématiques" },
          is_optional: false,
          weekly_hours: "4.0",
          assignment: {
            id: "ta-1",
            status: "active",
            start_date: "2026-09-07",
            end_date: null,
            weekly_hours: null,
            version: 1,
            teacher: { id: "t-1", display_name: "Kalala Grâce" },
          },
          next: null,
          replacements: [],
        },
        {
          class_subject_id: "cs-fr",
          subject: { id: "s-2", code: "FR", name: "Français" },
          is_optional: false,
          weekly_hours: "5.0",
          assignment: null,
          next: null,
          replacements: [],
        },
        {
          class_subject_id: "cs-info",
          subject: { id: "s-3", code: "INFO", name: "Informatique" },
          is_optional: true,
          weekly_hours: null,
          assignment: {
            id: "ta-3",
            status: "suspended",
            start_date: "2026-09-07",
            end_date: null,
            weekly_hours: null,
            version: 1,
            teacher: { id: "t-2", display_name: "Ngoy Henri" },
          },
          next: null,
          replacements: [],
        },
      ],
      unassigned_count: 2,
    },
    {
      class: { id: "cl-b", display_name: "1re Électronique B" },
      grade: { id: "g-1", name: "1re année" },
      editable: false,
      homeroom: {
        id: "h-1",
        start_date: "2026-09-07",
        end_date: null,
        version: 1,
        teacher: { id: "t-2", display_name: "Ngoy Henri" },
      },
      homeroom_next: null,
      homeroom_replacements: [],
      courses: [],
      unassigned_count: 0,
    },
  ],
};
