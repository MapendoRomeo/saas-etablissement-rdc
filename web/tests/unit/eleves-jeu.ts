/** Jeu de données des tests d'écran élèves, familles et inscriptions. */

import type {
  Classe,
  Eleve,
  InscriptionAvecHistorique,
  LienTuteur,
  LigneInscription,
  Tuteur,
} from "@/features/eleves/types";

export const DIRECTION = {
  is_owner: true,
};

export const CLASSE_A: Classe = {
  id: "c-a",
  display_name: "1re Électronique A",
  capacity: 40,
  student_count: 28,
  status: "active",
};

export const CLASSE_B: Classe = {
  id: "c-b",
  display_name: "1re Électronique B",
  capacity: 30,
  student_count: 30,
  status: "active",
};

export const INSCRIPTION: InscriptionAvecHistorique = {
  id: "i-1",
  number: "INS-2026-00001",
  academic_year: { id: "a-2026", name: "2026-2027", status: "active" },
  class: { id: "c-a", display_name: "1re Électronique A" },
  enrollment_date: "2026-09-07",
  status: "active",
  exit_date: null,
  exit_reason: null,
  version: 3,
  class_history: [
    {
      class: { id: "c-a", display_name: "1re Électronique A" },
      start_date: "2026-09-07",
      end_date: null,
      reason: null,
      changed_by: { user_id: "u-1", label: "Jean Mukendi" },
    },
  ],
};

export const LIEN: LienTuteur = {
  link_id: "l-1",
  guardian_id: "t-1",
  person: {
    id: "p-9",
    last_name: "Kabila",
    middle_name: null,
    first_name: "Irène",
    display_name: "Kabila Irène",
  },
  phone: "+243812345678",
  email: "irene@exemple.cd",
  occupation: "Infirmière",
  relationship_type: "mother",
  is_primary: true,
  is_legal: true,
  verified: false,
  verified_at: null,
  account_email: null,
  account: { status: "none", email: null, expires_at: null },
};

export const ELEVE: Eleve = {
  id: "e-1",
  person_id: "p-1",
  matricule: "ELV-2026-00001",
  last_name: "Kabila",
  middle_name: null,
  first_name: "Aline",
  display_name: "Kabila Aline",
  gender: "F",
  birth_date: "2012-03-14",
  birth_place: "Kinshasa",
  nationality: null,
  phone: null,
  email: null,
  address: "12, av. Lumumba",
  permit_number: null,
  category: null,
  admission_date: "2026-09-01",
  notes: null,
  account: { status: "none", email: null, expires_at: null },
  status: "active",
  archived_at: null,
  archive_reason: null,
  version: 2,
  current_enrollment: INSCRIPTION,
  enrollments: [INSCRIPTION],
  guardians: [LIEN],
  guardians_visible: true,
};

export const TUTEUR: Tuteur = {
  id: "t-1",
  person: LIEN.person,
  gender: "F",
  phone: "+243812345678",
  email: "irene@exemple.cd",
  address: null,
  occupation: "Infirmière",
  status: "active",
  account: { status: "none", email: null, expires_at: null },
  children: [
    {
      link_id: "l-1",
      student: ELEVE,
      student_status: "active",
      class: INSCRIPTION.class,
      relationship_type: "mother",
      is_primary: true,
      is_legal: true,
      verified: false,
    },
  ],
  version: 1,
};

export const LIGNE_INSCRIPTION: LigneInscription = {
  ...INSCRIPTION,
  student: ELEVE,
  gender: "F",
  birth_date: "2012-03-14",
};

export const page = <T>(items: T[], total = items.length) => ({
  corps: { items, page: 1, page_size: 25, total },
});

export const refus = (code: string, message: string, data?: unknown) => ({
  statut: 409,
  corps: { code, message, details: [], request_id: "req_1", data },
});
