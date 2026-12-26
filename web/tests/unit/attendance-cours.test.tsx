/** L'appel par cours : la journée heure par heure (FR-ATT-001). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranPresences } from "@/features/attendance/ecran-presences";
import { nommerAbsences, nommerSeance } from "@/features/attendance/libelles";
import { lienAppelDuCours, lienJournee } from "@/features/attendance/liens";
import type {
  CoursDuJour,
  JourneeDeCours,
  ResumeFeuille,
} from "@/features/attendance/types";
import { routeur } from "../aide/navigation";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const A = { id: "c-1", display_name: "1re Électronique A" };
const B = { id: "c-2", display_name: "1re Électronique B" };
const HEURES = {
  premiere: { id: "h-1", label: "1re heure", start_time: "07:30", end_time: "08:20" },
  deuxieme: { id: "h-2", label: "2e heure", start_time: "08:20", end_time: "09:10" },
};

const feuille = (partiel: Partial<ResumeFeuille> = {}): ResumeFeuille => ({
  id: "f-1",
  status: "submitted",
  session_type: "course",
  half_day: null,
  slot_label: "1re heure",
  start_time: "07:30",
  subject_name: "Mathématiques",
  present: 26,
  absent: 2,
  justified: 0,
  late: 0,
  submitted_at: "2026-10-05T07:00:00Z",
  ...partiel,
});

const cours = (
  classe: typeof A,
  slot: CoursDuJour["slot"],
  matiere: string,
  partiel: Partial<CoursDuJour> = {},
): CoursDuJour => ({
  class: classe,
  slot,
  subject: { id: `m-${matiere}`, name: matiere },
  teacher: { id: "t-1", display_name: "Kalala Grâce" },
  room: null,
  mine: true,
  student_count: 28,
  can_record: true,
  session: null,
  ...partiel,
});

const COLLEGUE = {
  mine: false,
  can_record: false,
  teacher: { id: "t-2", display_name: "Ngoy Henri" },
  room: { id: "s-1", name: "Salle 4" },
};

const journee = (partiel: Partial<JourneeDeCours> = {}): JourneeDeCours => ({
  date: "2026-10-05",
  today: "2026-10-05",
  items: [
    cours(A, HEURES.premiere, "Mathématiques", { session: feuille() }),
    cours(A, HEURES.deuxieme, "Français"),
    cours(B, HEURES.deuxieme, "Informatique", COLLEGUE),
  ],
  classes_without_timetable: [],
  ...partiel,
});

function afficher(
  reponses: ReponsesApi,
  options: { url?: string; permissions?: string[] } = {},
) {
  const appels = simulerApi(reponses);
  rendreEcran(<EcranPresences />, {
    url: options.url ?? "/scolarite/presences?moment=cours",
    session: {
      permissions: options.permissions ?? ["attendance.read", "attendance.create"],
    },
  });
  return (methode: string) =>
    appels.mock.calls.map(([appel]) => appel).filter((a) => a.methode === methode);
}

const titres = async () =>
  (await screen.findAllByRole("heading", { level: 2 })).map(
    (titre) => titre.textContent,
  );

beforeEach(() => {
  // 08:30 à Kinshasa : la deuxième heure est en cours.
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-10-05T07:30:00Z") });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("appel par cours", () => {
  it("se lit heure par heure et ouvre la feuille du cours d'un geste", async () => {
    const user = userEvent.setup();
    const envois = afficher({
      "GET /attendance/lessons": { corps: journee() },
      "POST /attendance/sessions": { statut: 201, corps: { id: "f-9" } },
    });
    // L'heure en cours est nommée, pas seulement colorée.
    expect(await titres()).toEqual([
      "1re heure, 07:30 – 08:20",
      "2e heure, 08:20 – 09:10En ce moment",
    ]);
    expect(
      screen.getByText("lundi 5 octobre 2026 · 1 appel validé sur 2"),
    ).toBeVisible();
    expect(screen.getByText("26 présents · 2 absents")).toBeVisible();
    // Plusieurs lignes portent la même classe : le lien dit le cours.
    expect(
      screen.getByRole("link", { name: /1re Électronique A, Mathématiques, 07:30/ }),
    ).toHaveAttribute("href", "/scolarite/presences/f-1");

    const geste = screen.getByRole("button", {
      name: "Faire l'appel de 1re Électronique A, Français, 08:20",
    });
    expect(geste).toHaveClass("bg-bouton");
    await user.click(geste);
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/scolarite/presences/f-9"),
    );
    expect(envois("POST")[0]!.corps).toEqual({
      class_id: "c-1",
      date: "2026-10-05",
      session_type: "course",
      slot_id: "h-2",
    });
  });

  it("montre d'abord ses cours, et ceux de ses collègues à la demande", async () => {
    const user = userEvent.setup();
    afficher({ "GET /attendance/lessons": { corps: journee() } });
    const autres = await screen.findByRole("button", {
      name: "Voir 1 autre cours de mes classes",
    });
    expect(screen.queryByText("1re Électronique B")).not.toBeInTheDocument();
    await user.click(autres);
    expect(await screen.findByText("1re Électronique B")).toBeVisible();
    // La matière, l'enseignant et la salle ; les siens se passent de son nom.
    expect(screen.getByText("Informatique · Ngoy Henri · Salle 4")).toBeVisible();
    expect(screen.getByText("Français")).toBeVisible();
    // Le cours du collègue se lit : son appel ne revient pas à cet enseignant.
    const gestes = screen.getAllByRole("button", { name: /^Faire l'appel de/ });
    expect(gestes.map((geste) => geste.getAttribute("aria-label"))).toEqual([
      "Faire l'appel de 1re Électronique A, Français, 08:20",
    ]);
    expect(screen.getByText("Pas encore fait")).toBeVisible();
    expect(
      screen.getByText("lundi 5 octobre 2026 · 1 appel validé sur 3"),
    ).toBeVisible();
    expect(window.location.search).toBe("?moment=cours&tous=1");
    await user.click(
      screen.getByRole("button", { name: "Voir seulement mes cours" }),
    );
    await waitFor(() =>
      expect(screen.queryByText("1re Électronique B")).not.toBeInTheDocument(),
    );
  });

  it("donne aussitôt tous les cours à un surveillant", async () => {
    afficher({
      "GET /attendance/lessons": {
        corps: journee({
          items: journee().items.map((seance) => ({
            ...seance,
            mine: false,
            can_record: true,
          })),
        }),
      },
    });
    expect(await screen.findByText("1re Électronique B")).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /mes classes|mes cours/ }),
    ).not.toBeInTheDocument();
    // Un seul geste plein : un cours de l'heure qui se tient.
    const gestes = screen.getAllByRole("button", { name: /^Faire l'appel de/ });
    expect(gestes.map((geste) => geste.classList.contains("bg-bouton"))).toEqual([
      true,
      false,
    ]);
  });

  it("montre le seul cours visé par un lien, puis la journée", async () => {
    const user = userEvent.setup();
    afficher(
      { "GET /attendance/lessons": { corps: journee() } },
      { url: lienAppelDuCours("c-1", "h-2") },
    );
    expect(await titres()).toEqual(["2e heure, 08:20 – 09:10En ce moment"]);
    await user.click(
      screen.getByRole("button", { name: "Voir les autres cours de la journée" }),
    );
    await waitFor(async () => expect(await titres()).toHaveLength(2));
    expect(window.location.search).toBe("?moment=cours");
  });

  it("montre toute la journée quand le cours visé a changé d'heure", async () => {
    afficher(
      { "GET /attendance/lessons": { corps: journee() } },
      { url: lienAppelDuCours("c-1", "h-ancienne") },
    );
    expect(await titres()).toHaveLength(2);
  });

  it("garde le focus en passant de la journée aux cours au clavier", async () => {
    const user = userEvent.setup();
    const envois = afficher(
      {
        "GET /attendance/today": {
          corps: { date: "2026-10-05", today: "2026-10-05", classes: [] },
        },
        "GET /attendance/lessons": { corps: journee() },
      },
      { url: "/scolarite/presences?moment=afternoon" },
    );
    await screen.findByText("Aucune classe à appeler.");
    screen.getByRole("radio", { name: "Après-midi" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(await titres()).toHaveLength(2);
    expect(screen.getByRole("radio", { name: "Cours" })).toHaveFocus();
    expect(window.location.search).toBe("?moment=cours");
    expect(envois("GET").map(({ chemin }) => chemin)).toEqual([
      "/attendance/today",
      "/attendance/lessons",
    ]);
  });

  it("garde une feuille dont le cours a changé de place, sans enseignant", async () => {
    afficher({
      "GET /attendance/lessons": {
        corps: journee({
          items: [
            cours(A, HEURES.premiere, "Mathématiques", {
              subject: null,
              teacher: null,
              session: feuille({ status: "open", present: 20, absent: 0 }),
            }),
          ],
        }),
      },
    });
    expect(await screen.findByText("8 sans statut")).toBeVisible();
    expect(screen.getAllByText("Cours").at(-1)).toBeVisible();
  });
});

describe("refus du serveur", () => {
  it("dit pourquoi l'appel ne s'ouvre pas, et laisse la journée à l'écran", async () => {
    const user = userEvent.setup();
    const message =
      "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire.";
    afficher({
      "GET /attendance/lessons": { corps: journee() },
      "POST /attendance/sessions": {
        statut: 403,
        corps: { code: "FORBIDDEN", message, details: [] },
      },
    });
    await user.click(
      await screen.findByRole("button", {
        name: "Faire l'appel de 1re Électronique A, Français, 08:20",
      }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(await titres()).toHaveLength(2);
    expect(routeur.push).not.toHaveBeenCalled();
  });
});

describe("journée sans cours", () => {
  const SANS_EMPLOI = journee({ items: [], classes_without_timetable: [A, B] });

  it("mène qui le peut à l'emploi du temps à publier", async () => {
    afficher(
      { "GET /attendance/lessons": { corps: SANS_EMPLOI } },
      { permissions: ["attendance.read", "timetable.read", "timetable.publish"] },
    );
    expect(
      await screen.findByText("Aucun emploi du temps n'est publié."),
    ).toBeVisible();
    expect(
      screen.getByRole("link", { name: "Ouvrir l'emploi du temps" }),
    ).toHaveAttribute("href", "/scolarite/emploi-du-temps");
  });

  it("oriente l'enseignant vers l'appel de la journée", async () => {
    const user = userEvent.setup();
    afficher({
      "GET /attendance/lessons": { corps: SANS_EMPLOI },
      "GET /attendance/today": {
        corps: { date: "2026-10-05", today: "2026-10-05", classes: [] },
      },
    });
    expect(
      await screen.findByText(/Demandez à la direction de le publier/),
    ).toBeVisible();
    expect(
      screen.queryByRole("link", { name: "Ouvrir l'emploi du temps" }),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Voir l'appel de la journée" }),
    );
    expect(await screen.findByText("Aucune classe à appeler.")).toBeVisible();
    expect(window.location.search).toBe("");
  });

  it("distingue un jour sans cours d'un emploi du temps absent", async () => {
    afficher({ "GET /attendance/lessons": { corps: journee({ items: [] }) } });
    expect(await screen.findByText("Aucun cours ce jour-là.")).toBeVisible();
  });

  it("nomme les classes dont les cours manquent, et celles sans élève", async () => {
    afficher({
      "GET /attendance/lessons": {
        corps: journee({
          items: [
            cours(A, HEURES.premiere, "Mathématiques"),
            cours({ id: "c-3", display_name: "1re C" }, HEURES.premiere, "Français", {
              student_count: 0,
            }),
          ],
          classes_without_timetable: [B],
        }),
      },
    });
    expect(
      await screen.findByText(/Sans emploi du temps publié, donc sans cours ici : 1re Électronique B/),
    ).toBeVisible();
    expect(
      screen.getByText("Aucun élève inscrit à cette date : 1re C."),
    ).toBeVisible();
    expect(
      screen.getByText("lundi 5 octobre 2026 · 0 appel validé sur 1"),
    ).toBeVisible();
    const liste = screen.getByRole("region", { name: "1re heure, 07:30 – 08:20" });
    expect(within(liste).getAllByRole("listitem")).toHaveLength(1);
  });

  it("se rattrape après une panne sans perdre la date", async () => {
    afficher(
      {
        "GET /attendance/lessons": {
          statut: 500,
          corps: { code: "INTERNAL_ERROR", message: "Erreur interne.", details: [] },
        },
      },
      { url: "/scolarite/presences?moment=cours&date=2026-10-02" },
    );
    expect(
      await screen.findByText("Les appels du jour n'ont pas pu être chargés."),
    ).toBeVisible();
    expect(screen.getByLabelText("Date de l'appel")).toHaveValue("2026-10-02");
    expect(screen.getByRole("radio", { name: "Cours" })).toBeChecked();
  });
});

describe("appels passés", () => {
  it("dit le cours et son heure dans la liste des feuilles d'une classe", async () => {
    const bilan = { present: 26, absent: 2, justified: 0, late: 0, total: 28, rate: "92.86" };
    afficher(
      {
        "GET /academics/classes": { corps: { items: [A] } },
        "GET /attendance/classes/c-1/summary": {
          corps: {
            class: A,
            from: "2026-09-07",
            to: "2027-07-02",
            session_count: 1,
            summary: bilan,
            items: [],
          },
        },
        "GET /attendance/sessions": {
          corps: {
            items: [
              {
                ...feuille(),
                class: A,
                date: "2026-10-05",
                taken_by: { user_id: "u-2", label: "Grâce Kalala" },
              },
            ],
            page: 1,
            page_size: 25,
            total: 1,
          },
        },
      },
      { url: "/scolarite/presences?onglet=assiduite" },
    );
    const tableau = await screen.findByRole("table", {
      name: "Feuilles d'appel de la classe",
    });
    expect(tableau).toHaveTextContent("Mathématiques, 1re heure, 07:30");
  });
});

describe("assiduité d'une école qui n'appelle que ses cours", () => {
  it("compte des cours manqués, dans les chiffres comme dans le tableau", async () => {
    const bilan = {
      present: 30,
      absent: 6,
      justified: 0,
      late: 0,
      total: 36,
      rate: "83.33",
      absent_lessons: 6,
      justified_lessons: 0,
    };
    afficher(
      {
        "GET /academics/classes": { corps: { items: [A] } },
        "GET /attendance/classes/c-1/summary": {
          corps: {
            class: A,
            from: "2026-09-07",
            to: "2027-07-02",
            session_count: 6,
            summary: bilan,
            items: [
              {
                enrollment_id: "i-1",
                student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
                summary: bilan,
              },
            ],
          },
        },
        "GET /attendance/sessions": {
          corps: { items: [], page: 1, page_size: 25, total: 0 },
        },
      },
      { url: "/scolarite/presences?onglet=assiduite" },
    );
    expect(await screen.findByText("Cours manqués non justifiés")).toBeVisible();
    expect(
      screen.getByRole("columnheader", { name: "Cours manqués" }),
    ).toBeVisible();
    expect(screen.queryByText(/^Absences? non/)).not.toBeInTheDocument();
  });

  it("nomme l'unité, et la part des cours quand des journées s'y mêlent", () => {
    expect(nommerAbsences(2)).toBe("absences");
    expect(nommerAbsences(1, 0, "non justifié")).toBe("absence non justifiée");
    expect(nommerAbsences(6, 6)).toBe("cours manqués");
    expect(nommerAbsences(6, 6, "non justifié")).toBe(
      "cours manqués non justifiés",
    );
    expect(nommerAbsences(1, 1, "à justifier")).toBe("cours manqué à justifier");
    expect(nommerAbsences(5, 3, "à justifier")).toBe(
      "absences à justifier, dont 3 cours",
    );
    expect(nommerAbsences(0, 0, "justifié")).toBe("absence justifiée");
  });
});

describe("libellés d'un cours", () => {
  it("nomme la matière, l'heure du cours et son début", () => {
    expect(nommerSeance(feuille())).toBe("Mathématiques, 1re heure, 07:30");
    expect(nommerSeance(feuille({ subject_name: null }))).toBe(
      "Cours, 1re heure, 07:30",
    );
  });

  it("ramène d'une feuille à la liste d'où elle vient", () => {
    const date = "2026-10-05";
    const vers = (partiel: Partial<ResumeFeuille>) =>
      lienJournee({ ...feuille(partiel), date });
    expect(vers({})).toBe("/scolarite/presences?date=2026-10-05&moment=cours");
    expect(vers({ session_type: "daily" })).toBe(
      "/scolarite/presences?date=2026-10-05",
    );
    expect(vers({ session_type: "half_day", half_day: "morning" })).toBe(
      "/scolarite/presences?date=2026-10-05&moment=morning",
    );
  });
});
