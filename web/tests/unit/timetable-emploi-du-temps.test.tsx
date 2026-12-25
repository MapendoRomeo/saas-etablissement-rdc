/** Emploi du temps : suivi des classes, grille au clavier, conflits, publication. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranEmploiDuTemps } from "@/features/timetable/ecran-emploi-du-temps";
import type {
  CoursPlanifie,
  Creneau,
  OptionsCase,
  Recapitulatif,
  VueClasse,
  VueEnsemble,
} from "@/features/timetable/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const CLASSE = { id: "c-1", display_name: "1re Électronique A" };
const URL_CLASSE = "/scolarite/emploi-du-temps?vue=classe&id=c-1";
const GESTION = [
  "timetable.read",
  "timetable.manage",
  "timetable.publish",
  "academic.timetable_slot.manage",
  "assignment.manage",
];

const creneaux: Creneau[] = [
  { id: "l1", day_of_week: 1, start_time: "08:00", end_time: "08:50" },
  { id: "l2", day_of_week: 1, start_time: "08:50", end_time: "09:40" },
  { id: "m1", day_of_week: 2, start_time: "08:00", end_time: "08:50" },
  { id: "m2", day_of_week: 2, start_time: "08:50", end_time: "09:40" },
].map((c) => ({
  ...c,
  education_level_id: null,
  label: c.start_time === "08:00" ? "1re heure" : "2e heure",
  sequence: 1,
  active: true,
  version: 1,
}));

function cours(id: string, creneau: string, matiere = "Mathématiques"): CoursPlanifie {
  const c = creneaux.find(({ id: cle }) => cle === creneau)!;
  return {
    id,
    slot_id: creneau,
    slot_label: c.label,
    day_of_week: c.day_of_week,
    start_time: c.start_time,
    end_time: c.end_time,
    class_subject_id: matiere === "Mathématiques" ? "cs-m" : "cs-f",
    subject: { id: matiere, name: matiere },
    class: CLASSE,
    teacher: { id: "t-1", display_name: "Kalala Grâce" },
    room: { id: "s-1", name: "Salle 12" },
  };
}

const volumes = [
  {
    class_subject_id: "cs-m",
    subject: { id: "Mathématiques", name: "Mathématiques" },
    is_optional: false,
    teacher: { id: "t-1", display_name: "Kalala Grâce" },
    weekly_hours: "4.0",
    planned_hours: "1",
    planned_minutes: 50,
    planned_sessions: 1,
  },
  {
    class_subject_id: "cs-f",
    subject: { id: "Français", name: "Français" },
    is_optional: false,
    teacher: null,
    weekly_hours: null,
    planned_hours: "0",
    planned_minutes: 0,
    planned_sessions: 0,
  },
];

const resume = (revision: number, version: number) => ({
  revision,
  version,
  updated_at: "2026-12-24T07:42:00Z",
  published_at: null,
});

function vue(partiel: Partial<VueClasse> = {}): VueClasse {
  return {
    class: CLASSE,
    academic_year: { id: "a-2026", name: "2026-2027" },
    revision: 1,
    version: 3,
    status: "published",
    published_at: "2026-12-20T09:00:00Z",
    slots: creneaux,
    entries: [cours("e-1", "l1")],
    draft: null,
    published: { ...resume(1, 3), published_at: "2026-12-20T09:00:00Z" },
    editable: true,
    courses: volumes,
    conflicts: [],
    issues: [],
    ...partiel,
  };
}

const brouillon = (partiel: Partial<VueClasse> = {}) =>
  vue({
    status: "draft",
    revision: 2,
    version: 5,
    published_at: null,
    draft: resume(2, 5),
    ...partiel,
  });

const ensemble: VueEnsemble = {
  academic_year: { id: "a-2026", name: "2026-2027", status: "active" },
  can_manage: true,
  classes: [
    {
      ...CLASSE,
      level: "secondaire",
      published: { revision: 1, published_at: "2026-12-20T09:00:00Z" },
      draft: null,
      expected_hours: "30.0",
      planned_hours: "28",
      courses_without_teacher: 2,
      outdated: true,
    },
    {
      id: "c-2",
      display_name: "1re Électronique B",
      level: "secondaire",
      published: null,
      draft: {
        revision: 1,
        updated_at: "2026-12-24T07:42:00Z",
        conflict_count: 1,
      },
      expected_hours: null,
      planned_hours: "12",
      courses_without_teacher: 0,
      outdated: false,
    },
  ],
  teachers: [{ id: "t-1", display_name: "Kalala Grâce", planned_hours: "24" }],
  rooms: [{ id: "s-1", name: "Salle 12", code: "S12" }],
};

const options: OptionsCase = {
  slot: creneaux[2]!,
  current: null,
  student_count: 35,
  courses: [
    { ...volumes[0]!, available: true, busy: null },
    { ...volumes[1]!, available: false, busy: null },
    {
      ...volumes[0]!,
      class_subject_id: "cs-p",
      subject: { id: "Physique", name: "Physique" },
      available: false,
      busy: {
        blocking: true,
        message: "08:00 – 08:50, 1re Électronique B",
        class: { id: "c-2", display_name: "1re Électronique B" },
      },
    },
  ],
  rooms: [
    { id: "s-1", name: "Salle 12", code: "S12", capacity: 24, available: true, busy: null },
  ],
};

function api(reponses: ReponsesApi = {}) {
  return simulerApi({
    "GET /timetable/overview": { corps: ensemble },
    "GET /timetable/classes/c-1": ({ recherche }) => ({
      corps: recherche.get("status") === "draft" ? brouillon() : vue(),
    }),
    "GET /timetable/classes/c-1/options": { corps: options },
    ...reponses,
  });
}

const grille = () =>
  screen.findByRole("grid", { name: "Emploi du temps de 1re Électronique A" });

const gerer = { session: { permissions: GESTION } };

beforeEach(() => {
  // jsdom ne met pas en page : `scrollIntoView` n'y existe pas.
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => vi.unstubAllGlobals());

describe("suivi des classes", () => {
  it("montre l'avancement de chaque classe et ouvre sa grille", async () => {
    api();
    rendreEcran(<EcranEmploiDuTemps />, {
      url: "/scolarite/emploi-du-temps",
      ...gerer,
    });
    const tableau = await screen.findByRole("table", {
      name: "Emplois du temps des classes",
    });
    const [, a, b] = within(tableau).getAllByRole("row");
    expect(a).toHaveTextContent("Publié le 20/12/2026");
    expect(a).toHaveTextContent("28 h");
    expect(a).toHaveTextContent("30 h");
    expect(a).toHaveTextContent("Enseignant changé, à republier");
    expect(a).toHaveTextContent("2 cours sans enseignant");
    expect(b).toHaveTextContent("Brouillon");
    expect(b).toHaveTextContent("1 conflit");
    expect(
      within(a!).getByRole("link", { name: "1re Électronique A" }),
    ).toHaveAttribute("href", URL_CLASSE);
  });

  it("n'offre à un lecteur ni volumes, ni modification", async () => {
    const lecteur = vue();
    delete lecteur.courses;
    api({
      "GET /timetable/overview": {
        corps: {
          ...ensemble,
          can_manage: false,
          teachers: [],
          rooms: [],
          classes: [{ ...ensemble.classes[0]!, planned_hours: null }],
        },
      },
      "GET /timetable/classes/c-1": { corps: lecteur },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: URL_CLASSE,
      session: { permissions: ["timetable.read"] },
    });
    const tableau = await screen.findByRole("table", {
      name: "Emploi du temps de 1re Électronique A",
    });
    expect(within(tableau).getByText("Mathématiques")).toBeInTheDocument();
    expect(within(tableau).queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Modifier" })).not.toBeInTheDocument();
    expect(screen.queryByText("Heures par cours")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimer" })).toBeInTheDocument();
  });

  it("ouvre un enseignant sur ses propres cours", async () => {
    api({
      "GET /timetable/overview": {
        corps: { ...ensemble, can_manage: false, teachers: [], rooms: [] },
      },
      "GET /timetable/me": {
        corps: {
          ...vue(),
          profile: "teacher",
          planned_hours: "1",
          academic_year: { id: "a-2026", name: "2026-2027" },
        },
      },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: "/scolarite/emploi-du-temps",
      session: {
        permissions: ["timetable.read"],
        profiles: {
          teacher_id: "t-1",
          student_id: null,
          guardian_id: null,
          employee_id: null,
        },
      },
    });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Mes cours" }),
    ).toBeInTheDocument();
    const tableau = await screen.findByRole("table", {
      name: "Emploi du temps : Mes cours",
    });
    // Sur son propre agenda, la classe passe devant la matière.
    expect(within(tableau).getByText("1re Électronique A")).toBeInTheDocument();
    expect(screen.getByText("1 h par semaine")).toBeInTheDocument();
  });
});

describe("élaboration", () => {
  it("place un cours au clavier et adopte le brouillon renvoyé", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /timetable/classes/c-1/entries": {
        corps: brouillon({
          entries: [cours("e-1", "l1"), cours("e-2", "m1")],
        }),
      },
    });
    rendreEcran(<EcranEmploiDuTemps />, { url: URL_CLASSE, ...gerer });
    await user.click(await screen.findByRole("button", { name: "Modifier" }));
    expect(window.location.search).toContain("mode=brouillon");

    const tableau = await grille();
    const cases = within(tableau).getAllByRole("button");
    // Un seul arrêt de tabulation ; les flèches parcourent la grille.
    expect(cases.filter((c) => c.tabIndex === 0)).toHaveLength(1);
    cases[0]!.focus();
    await user.keyboard("{ArrowDown}{ArrowRight}{ArrowUp}");
    const mardi = within(tableau).getByRole("button", {
      name: "Mardi, 08:00 – 08:50 : libre",
    });
    expect(mardi).toHaveFocus();
    await user.keyboard("{Enter}");

    const feuille = await screen.findByRole("dialog", {
      name: "Mardi, 08:00 – 08:50",
    });
    // L'indisponibilité est expliquée à côté du cours, avant tout envoi.
    expect(
      await within(feuille).findByRole("radio", { name: "Physique" }),
    ).toBeDisabled();
    expect(
      within(feuille).getByText("Déjà pris : 08:00 – 08:50, 1re Électronique B"),
    ).toBeInTheDocument();
    expect(within(feuille).getByRole("radio", { name: "Français" })).toBeDisabled();
    expect(within(feuille).getByText("Aucun enseignant affecté")).toBeInTheDocument();

    await user.click(within(feuille).getByRole("radio", { name: "Mathématiques" }));
    await user.click(
      within(feuille).getByRole("button", { name: "Placer le cours" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "PUT");
    // Pas de version : le brouillon naît de cette modification.
    expect(envoi?.corps).toEqual({
      slot_id: "m1",
      class_subject_id: "cs-m",
      room_id: null,
      version: null,
    });
    const occupee = await within(await grille()).findByRole("button", {
      name: "Mardi, 08:00 – 08:50 : Mathématiques, Kalala Grâce, Salle 12",
    });
    await waitFor(() => expect(occupee).toHaveFocus());
    expect(screen.getByText(/2 séances placées sur 4/)).toBeInTheDocument();
  });

  it("explique un conflit dans la feuille et garde la saisie", async () => {
    const user = userEvent.setup();
    const message =
      "Kalala Grâce a déjà cours en 1re Électronique B (Physique), mardi de 08:00 à 08:50.";
    api({
      "PUT /timetable/classes/c-1/entries": {
        statut: 409,
        corps: {
          code: "TIMETABLE_CONFLICT",
          message,
          details: [],
          request_id: "req_7",
          data: { conflicts: [] },
        },
      },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: `${URL_CLASSE}&mode=brouillon`,
      ...gerer,
    });
    await user.click(
      within(await grille()).getByRole("button", {
        name: "Mardi, 08:00 – 08:50 : libre",
      }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.click(
      await within(feuille).findByRole("radio", { name: "Mathématiques" }),
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Placer le cours" }),
    );
    expect(await within(feuille).findByText(message)).toBeInTheDocument();
    expect(
      within(feuille).getByRole("radio", { name: "Mathématiques" }),
    ).toBeChecked();
  });

  it("retire un cours avec la touche Suppr, à la version affichée", async () => {
    const user = userEvent.setup();
    const appels = api({
      "GET /timetable/classes/c-1": ({ recherche }) => ({
        corps:
          recherche.get("status") === "draft"
            ? brouillon()
            : vue({ draft: resume(2, 5) }),
      }),
      "DELETE /timetable/entries/e-1": { corps: brouillon({ entries: [] }) },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: `${URL_CLASSE}&mode=brouillon`,
      ...gerer,
    });
    const occupee = within(await grille()).getByRole("button", {
      name: /^Lundi, 08:00 – 08:50 : Mathématiques/,
    });
    occupee.focus();
    await user.keyboard("{Delete}");
    await within(await grille()).findByRole("button", {
      name: "Lundi, 08:00 – 08:50 : libre",
    });
    const retrait = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "DELETE");
    expect(retrait?.recherche.get("version")).toBe("5");
  });

  it("relie chaque conflit à sa case et distingue un simple brouillon", async () => {
    const user = userEvent.setup();
    const conflit = {
      type: "teacher" as const,
      entry_id: "e-1",
      slot_id: "l1",
      day_of_week: 1,
      start_time: "08:00",
      end_time: "08:50",
    };
    api({
      "GET /timetable/classes/c-1": ({ recherche }) => ({
        corps:
          recherche.get("status") === "draft"
            ? brouillon({
                entries: [cours("e-1", "l1"), cours("e-2", "m2")],
                conflicts: [
                  { ...conflit, blocking: true, message: "Conflit du lundi." },
                  {
                    ...conflit,
                    entry_id: "e-2",
                    slot_id: "m2",
                    blocking: false,
                    message: "Brouillon du mardi.",
                  },
                ],
              })
            : vue({ draft: resume(2, 5) }),
      }),
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: `${URL_CLASSE}&mode=brouillon`,
      ...gerer,
    });
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("1 point est à régler avant de publier.");
    expect(alerte).toHaveTextContent("Conflit du lundi.");
    expect(
      screen.getByText("1 cours est aussi prévu dans un autre brouillon."),
    ).toBeInTheDocument();
    await user.click(within(alerte).getByRole("button", { name: "Voir la case" }));
    expect(
      within(await grille()).getByRole("button", { name: /^Lundi, 08:00.*conflit$/ }),
    ).toHaveFocus();
  });
});

describe("publication", () => {
  const recap: Recapitulatif = {
    class: CLASSE,
    revision: 2,
    version: 5,
    published: { revision: 1, published_at: "2026-12-20T09:00:00Z" },
    ready: true,
    entry_count: 2,
    conflicts: [],
    issues: [],
    courses: volumes,
    changes: {
      added: [cours("e-2", "m1", "Français")],
      removed: [],
      modified: [],
    },
    recipients: { teachers: 1, families: 12 },
  };
  const avecBrouillon: ReponsesApi = {
    "GET /timetable/classes/c-1": ({ recherche }) => ({
      corps:
        recherche.get("status") === "draft"
          ? brouillon()
          : vue({ draft: resume(2, 5) }),
    }),
  };

  it("récapitule les changements, les écarts et les destinataires", async () => {
    const user = userEvent.setup();
    const appels = api({
      ...avecBrouillon,
      "GET /timetable/classes/c-1/review": { corps: recap },
      "POST /timetable/classes/c-1/publish": {
        corps: vue({ revision: 2, notified: { teachers: 1, families: 12 } }),
      },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: `${URL_CLASSE}&mode=brouillon`,
      ...gerer,
    });
    await grille();
    await user.click(screen.getByRole("button", { name: "Vérifier et publier" }));
    const dialogue = await screen.findByRole("dialog", {
      name: "Publier l'emploi du temps de 1re Électronique A",
    });
    expect(
      await within(dialogue).findByText("Français ajouté, mardi 08:00 – 08:50"),
    ).toBeInTheDocument();
    expect(within(dialogue).getByText(/Mathématiques : 1 h sur 4 h/)).toBeInTheDocument();
    expect(
      within(dialogue).getByText("1 enseignant et 12 comptes familles"),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Publier l'emploi du temps" }),
    );
    await waitFor(() =>
      expect(window.location.search).not.toContain("mode=brouillon"),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "POST");
    expect(envoi?.recherche.get("version")).toBe("5");
    expect(
      await screen.findByRole("button", { name: "Modifier" }),
    ).toBeInTheDocument();
  });

  it("n'offre pas de publier tant qu'un conflit subsiste", async () => {
    const user = userEvent.setup();
    api({
      ...avecBrouillon,
      "GET /timetable/classes/c-1/review": {
        corps: {
          ...recap,
          ready: false,
          conflicts: [
            {
              type: "room",
              blocking: true,
              message: "Salle 12 accueille déjà 1re Électronique B.",
              entry_id: "e-1",
              slot_id: "l1",
              day_of_week: 1,
              start_time: "08:00",
              end_time: "08:50",
            },
          ],
        },
      },
    });
    rendreEcran(<EcranEmploiDuTemps />, {
      url: `${URL_CLASSE}&mode=brouillon`,
      ...gerer,
    });
    await grille();
    await user.click(screen.getByRole("button", { name: "Vérifier et publier" }));
    const dialogue = await screen.findByRole("dialog");
    expect(
      await within(dialogue).findByText(/Salle 12 accueille déjà/),
    ).toBeInTheDocument();
    expect(
      within(dialogue).queryByRole("button", { name: "Publier l'emploi du temps" }),
    ).not.toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Revenir au brouillon" }),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
