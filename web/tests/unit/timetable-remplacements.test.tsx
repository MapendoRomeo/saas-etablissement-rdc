/** FR-TTB-006 : l'emploi du temps dit qui remplace qui, sur chaque écran qui le montre. */

import { screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { JourneeEnseignant } from "@/features/reporting/journee-enseignant";
import type { Journee } from "@/features/reporting/types";
import { EcranEmploiDuTemps } from "@/features/timetable/ecran-emploi-du-temps";
import type { CoursPlanifie, Creneau } from "@/features/timetable/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const CRENEAU: Creneau = {
  id: "l1",
  education_level_id: null,
  day_of_week: 1,
  start_time: "08:00",
  end_time: "08:50",
  label: "1re heure",
  sequence: 1,
  active: true,
  version: 1,
};

const COURS: CoursPlanifie = {
  id: "s-1",
  slot_id: "l1",
  slot_label: "1re heure",
  day_of_week: 1,
  start_time: "08:00",
  end_time: "08:50",
  class_subject_id: "cs-m",
  subject: { id: "m", name: "Mathématiques" },
  class: { id: "c-1", display_name: "1re Électronique A" },
  teacher: { id: "t-3", display_name: "Mwamba Joël (remplacement)" },
  replaces: { id: "t-1", display_name: "Kalala Grâce", until: "2027-01-15" },
  room: null,
};

const SEMAINE = {
  academic_year: { id: "a-2026", name: "2026-2027" },
  profile: "teacher",
  planned_hours: "1",
  status: "published",
  published_at: "2026-12-20T09:00:00Z",
  slots: [CRENEAU],
  entries: [COURS],
  replaced_entries: [],
};

const PROFIL = {
  teacher_id: "t-3",
  student_id: null,
  guardian_id: null,
  employee_id: "e-3",
};

function ouvrirLaMienne(semaine: object) {
  simulerApi({
    "GET /timetable/overview": {
      corps: {
        academic_year: { ...SEMAINE.academic_year, status: "active" },
        can_manage: false,
        classes: [],
        teachers: [],
        rooms: [],
      },
    },
    "GET /timetable/me": { corps: semaine },
  });
  rendreEcran(<EcranEmploiDuTemps />, {
    url: "/scolarite/emploi-du-temps",
    session: { permissions: ["timetable.read"], profiles: PROFIL },
  });
}

const journee = (partiel: Partial<Journee> = {}): Journee => ({
  date: "2027-01-11",
  courses: [],
  classes: [],
  evaluations: [],
  evaluations_total: 0,
  ...partiel,
});

afterEach(() => vi.unstubAllGlobals());

describe("remplacements dans l'emploi du temps", () => {
  it("dit au remplaçant qui il remplace, sur la séance et sur son prochain cours", async () => {
    ouvrirLaMienne(SEMAINE);
    expect(
      (await screen.findAllByText("Remplace Kalala Grâce")).length,
    ).toBeGreaterThan(0);
    expect(
      screen.getByText("Vous remplacez Kalala Grâce."),
    ).toBeInTheDocument();
  });

  it("garde à la personne remplacée la liste de ce qu'elle a confié, même sans autre cours", async () => {
    ouvrirLaMienne({
      ...SEMAINE,
      planned_hours: "0",
      entries: [],
      replaced_entries: [COURS],
    });
    const confies = await screen.findByRole("region", {
      name: "Assurés par un remplaçant",
    });
    expect(within(confies).getByRole("listitem")).toHaveTextContent(
      "1re Électronique A, Mathématiques, lundi à 08:00Mwamba Joël (remplacement) jusqu'au 15/01/2027",
    );
  });

  it("le dit aussi dans la journée de l'accueil", () => {
    rendreEcran(
      <JourneeEnseignant
        journee={journee({
          courses: [
            {
              slot_id: "l1",
              start_time: "08:00",
              end_time: "08:50",
              class: COURS.class,
              subject: "Mathématiques",
              room: null,
              replaces: "Kalala Grâce",
              attendance: "missing",
            },
          ],
          classes: [
            {
              class: COURS.class,
              is_homeroom: false,
              student_count: 28,
              attendance: "missing",
            },
          ],
        })}
      />,
      { session: { permissions: ["attendance.create"], profiles: PROFIL } },
    );
    expect(screen.getByText("Remplace Kalala Grâce")).toBeInTheDocument();
  });

  it("n'annonce pas « aucune classe confiée » à qui est seulement remplacé", () => {
    rendreEcran(<JourneeEnseignant journee={journee()} />, {
      session: { permissions: [], profiles: PROFIL },
    });
    expect(
      screen.getByText("Aucune classe n'est à votre charge aujourd'hui."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Voir mon service" }),
    ).toHaveAttribute("href", "/compte/service");
  });
});
