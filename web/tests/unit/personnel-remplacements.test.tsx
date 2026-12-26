import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranAffectations } from "@/features/personnel/ecran-affectations";
import { EcranFicheEmploye } from "@/features/personnel/ecran-fiche";
import type { Charge, VueAffectations } from "@/features/personnel/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import {
  CHARGE,
  CONTRAT,
  EFFETS,
  EMPLOYE,
  REMPLACEMENT,
  VUE,
  enPage,
  enseignant,
} from "./personnel-jeu";

const [CLASSE, ...AUTRES] = VUE.items;
const [MATHS, FRANCAIS, INFO] = CLASSE!.courses;

/** Grâce tient aussi la classe et le français : ses trois postes vont ensemble. */
const TOUT_A_GRACE: VueAffectations = {
  ...VUE,
  items: [
    {
      ...CLASSE!,
      homeroom: {
        id: "h-a",
        start_date: "2026-09-07",
        end_date: null,
        version: 1,
        teacher: { id: "t-1", display_name: "Kalala Grâce" },
      },
      courses: [
        MATHS!,
        { ...FRANCAIS!, assignment: { ...MATHS!.assignment!, id: "ta-2" } },
        INFO!,
      ],
    },
    ...AUTRES,
  ],
};

function ouvrir(vue: VueAffectations, reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    "GET /staff/assignments/overview": { corps: vue },
    "GET /staff/teachers": enPage([enseignant("t-3", "Mwamba Joël")]),
    ...reponses,
  });
  rendreEcran(<EcranAffectations />, {
    url: "/personnel/affectations",
    session: { permissions: ["assignment.manage", "teacher.read"] },
  });
  return () =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode !== "GET")
      .map(({ methode, chemin, corps }) => ({ methode, chemin, corps }));
}

/** Sans pause entre les frappes. */
const clavier = () => userEvent.setup({ delay: null });

async function choisirDansLeMenu(user: UserEvent, menu: string, action: string) {
  await user.click(await screen.findByRole("button", { name: menu }));
  await user.click(await screen.findByRole("menuitem", { name: action }));
}

const dater = (champ: HTMLElement, date: string) =>
  fireEvent.change(champ, { target: { value: date } });

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("remplacer pour une période", () => {
  it("n'envoie rien sans remplaçant ni motif", async () => {
    const user = clavier();
    const envois = ouvrir(VUE);
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Remplacer pour une période",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Remplacer Kalala Grâce",
    });
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer le remplacement",
      }),
    );
    expect(
      await within(panneau).findAllByText("Choisissez le remplaçant."),
    ).not.toHaveLength(0);
    expect(
      within(panneau).getAllByText("Indiquez le motif."),
    ).not.toHaveLength(0);
    expect(envois()).toHaveLength(0);
  });

  it("confie quelques jours les cours choisis, avec leurs dates et leur motif", async () => {
    const user = clavier();
    const envois = ouvrir(TOUT_A_GRACE, {
      "POST /staff/replacements": {
        statut: 201,
        corps: { items: [REMPLACEMENT], warnings: [] },
      },
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Remplacer pour une période",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Remplacer Kalala Grâce",
    });
    // Seul le cours demandé est coché ; ses autres postes sont à portée.
    const coches = within(panneau).getAllByRole("checkbox");
    expect(coches).toHaveLength(3);
    expect(
      within(panneau).getByRole("checkbox", {
        name: "Mathématiques, 1re Électronique A",
      }),
    ).toBeChecked();
    const titulaire = within(panneau).getByRole("checkbox", {
      name: "Titulaire de 1re Électronique A",
    });
    expect(titulaire).not.toBeChecked();
    await user.click(titulaire);
    await user.click(within(panneau).getByRole("combobox", { name: /Remplaçant/ }));
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    dater(within(panneau).getByLabelText("Du"), "2026-11-02");
    dater(within(panneau).getByLabelText(/^Au/), "2026-11-13");
    await user.type(within(panneau).getByLabelText("Motif"), "Formation");
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer le remplacement",
      }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]).toEqual({
      methode: "POST",
      chemin: "/staff/replacements",
      corps: {
        substitute_id: "t-3",
        start_date: "2026-11-02",
        end_date: "2026-11-13",
        reason: "Formation",
        courses: ["cs-math"],
        homerooms: ["cl-a"],
      },
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("vaut pour un seul jour sans date de fin, et montre un conflit d'horaire sans le cacher", async () => {
    const user = clavier();
    const envois = ouvrir(VUE, {
      "POST /staff/replacements": {
        statut: 201,
        corps: {
          items: [REMPLACEMENT],
          warnings: [
            {
              code: "TEACHER_BUSY",
              message: "Mwamba Joël a déjà cours à la même heure : lundi à 8 h.",
            },
          ],
        },
      },
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Remplacer pour une période",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Remplacer Kalala Grâce",
    });
    // Un seul poste à elle dans cette classe : rien à cocher.
    expect(within(panneau).queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(within(panneau).getByRole("combobox", { name: /Remplaçant/ }));
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    dater(within(panneau).getByLabelText("Du"), "2026-11-02");
    await user.type(within(panneau).getByLabelText("Motif"), "Réunion");
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer le remplacement",
      }),
    );
    expect(
      await within(panneau).findByText(/a déjà cours à la même heure/),
    ).toBeInTheDocument();
    expect(envois()).toHaveLength(1);
    expect(envois()[0]!.corps).toMatchObject({
      start_date: "2026-11-02",
      end_date: null,
      courses: ["cs-math"],
      homerooms: [],
    });
    await user.click(
      within(panneau).getByRole("button", { name: "J'ai compris" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("dit au moment de choisir qui est en congé ou n'a pas de compte", async () => {
    const user = clavier();
    ouvrir(VUE, {
      "GET /staff/teachers": enPage([
        enseignant("t-3", "Mwamba Joël"),
        enseignant("t-4", "Tshala Marie", {
          employee: { id: "e-4", employee_number: "E-4", status: "on_leave" },
        }),
        enseignant("t-5", "Ilunga Sara", { employee: null, has_account: false }),
      ]),
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Remplacer pour une période",
    );
    const panneau = await screen.findByRole("dialog");
    await user.click(within(panneau).getByRole("combobox", { name: /Remplaçant/ }));
    await screen.findByRole("option", { name: /Mwamba Joël/ });
    expect(
      screen.getAllByRole("option").map((option) => option.textContent),
    ).toEqual([
      "Mwamba Joël8 h confiées",
      "Tshala Marie8 h confiées, en congé",
      "Ilunga Sara8 h confiées, sans compte",
    ]);
  });

  it("garde la saisie quand le serveur refuse un chevauchement", async () => {
    const user = clavier();
    ouvrir(VUE, {
      "POST /staff/replacements": {
        statut: 409,
        corps: {
          code: "REPLACEMENT_OVERLAP",
          message:
            "Mathématiques, 1re Électronique A : Tshala Marie assure déjà un remplacement le 03/11/2026.",
        },
      },
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Remplacer pour une période",
    );
    const panneau = await screen.findByRole("dialog");
    await user.click(within(panneau).getByRole("combobox", { name: /Remplaçant/ }));
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    await user.type(within(panneau).getByLabelText("Motif"), "Réunion");
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer le remplacement",
      }),
    );
    expect(
      await within(panneau).findByText(/Tshala Marie assure déjà/),
    ).toBeInTheDocument();
    expect(within(panneau).getByLabelText("Motif")).toHaveValue("Réunion");
  });

  it("se lit dans la classe, et s'arrête avant l'heure après confirmation", async () => {
    const user = clavier();
    const envois = ouvrir(
      {
        ...VUE,
        items: [
          {
            ...CLASSE!,
            courses: [
              { ...MATHS!, replacements: [REMPLACEMENT] },
              FRANCAIS!,
              INFO!,
            ],
          },
          ...AUTRES,
        ],
      },
      { "POST /staff/replacements/r-1/cancel": { corps: REMPLACEMENT } },
    );
    // Plus long que la colonne d'un téléphone : la ligne se replie.
    expect(
      await screen.findByText(
        "Mwamba Joël remplace du 02/11/2026 au 13/11/2026",
      ),
    ).toHaveClass("whitespace-normal");
    // Le poste reste à Grâce : rien n'a été perdu.
    expect(
      screen.getByRole("combobox", {
        name: "Enseignant du cours Mathématiques",
      }),
    ).toHaveValue("Kalala Grâce");
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Arrêter le remplacement par Mwamba Joël",
    );
    const confirmation = await screen.findByRole("alertdialog", {
      name: "Arrêter ce remplacement ?",
    });
    expect(confirmation).toHaveTextContent(
      "Mwamba Joël perd l'accès tout de suite, et Kalala Grâce reprend aujourd'hui.",
    );
    expect(envois()).toHaveLength(0);
    await user.click(
      within(confirmation).getByRole("button", { name: "Arrêter" }),
    );
    await waitFor(() =>
      expect(envois()).toEqual([
        {
          methode: "POST",
          chemin: "/staff/replacements/r-1/cancel",
          corps: {},
        },
      ]),
    );
  });

  it("rappelle ce geste au moment de remplacer quelqu'un pour de bon", async () => {
    const user = clavier();
    ouvrir(VUE);
    await user.click(
      await screen.findByRole("combobox", {
        name: "Enseignant du cours Mathématiques",
      }),
    );
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    expect(
      await screen.findByRole("alertdialog", { name: "Remplacer Kalala Grâce ?" }),
    ).toHaveTextContent(/Pour une absence, choisissez plutôt/);
  });
});

describe("heures et dates d'une affectation", () => {
  it("corrige les heures et le dernier jour, avec la version lue", async () => {
    const user = clavier();
    const envois = ouvrir(VUE, {
      "PUT /staff/assignments/courses/ta-1": { corps: {} },
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Heures et dates",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Heures et dates",
    });
    expect(panneau).toHaveTextContent("Vide : 4 h, comme le prévoit la classe.");
    const champ = within(panneau).getByLabelText(/Heures par semaine/);
    await user.type(champ, "61");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer l'affectation" }),
    );
    expect(
      await within(panneau).findAllByText(/De 0,1 à 60 heures/),
    ).not.toHaveLength(0);
    expect(envois()).toHaveLength(0);

    await user.clear(champ);
    await user.type(champ, "3,5");
    dater(within(panneau).getByLabelText(/Dernier jour/), "2027-03-31");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer l'affectation" }),
    );
    await waitFor(() =>
      expect(envois()).toEqual([
        {
          methode: "PUT",
          chemin: "/staff/assignments/courses/ta-1",
          corps: { weekly_hours: "3.5", end_date: "2027-03-31", version: 1 },
        },
      ]),
    );
  });

  it("prévoit qui prendra le cours, et à partir de quand", async () => {
    const user = clavier();
    const envois = ouvrir(VUE, {
      "POST /staff/assignments/courses": {
        statut: 201,
        corps: { warnings: [] },
      },
    });
    await choisirDansLeMenu(
      user,
      "Actions pour Mathématiques",
      "Prévoir un changement",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Prévoir un changement",
    });
    expect(panneau).toHaveTextContent(
      "Kalala Grâce garde l'accès jusqu'à la veille",
    );
    await user.click(within(panneau).getByRole("combobox", { name: /Enseignant/ }));
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    dater(within(panneau).getByLabelText("Premier jour"), "2027-01-11");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer l'affectation" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toEqual({
      class_subject_id: "cs-math",
      teacher_id: "t-3",
      start_date: "2027-01-11",
      end_date: null,
      weekly_hours: null,
      replaces_id: "ta-1",
    });
  });

  it("montre le changement prévu et sait l'annuler", async () => {
    const user = clavier();
    const envois = ouvrir(
      {
        ...VUE,
        items: [
          {
            ...CLASSE!,
            courses: [
              {
                ...MATHS!,
                next: {
                  id: "ta-9",
                  start_date: "2027-01-11",
                  end_date: null,
                  version: 1,
                  teacher: { id: "t-3", display_name: "Mwamba Joël" },
                },
              },
              FRANCAIS!,
              INFO!,
            ],
          },
          ...AUTRES,
        ],
      },
      { "POST /staff/assignments/courses/ta-9/end": { corps: {} } },
    );
    expect(
      await screen.findByText("Mwamba Joël à partir du 11/01/2027"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Actions pour Mathématiques" }),
    );
    // Un seul changement prévu à la fois : le menu ne propose pas ce que l'API refuse.
    expect(
      screen.queryByRole("menuitem", { name: "Prévoir un changement" }),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("menuitem", { name: "Annuler le changement prévu" }),
    );
    const confirmation = await screen.findByRole("alertdialog", {
      name: "Annuler le changement prévu ?",
    });
    expect(confirmation).toHaveTextContent("Kalala Grâce continue.");
    await user.click(
      within(confirmation).getByRole("button", {
        name: "Annuler le changement",
      }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.chemin).toBe("/staff/assignments/courses/ta-9/end");
  });
});

describe("congé d'un enseignant", () => {
  const PERMISSIONS = [
    "employee.read",
    "employee.update",
    "employee.archive",
    "contract.read",
    "teacher.read",
  ];

  function ouvrirFiche(permissions: string[], reponses: ReponsesApi = {}) {
    let statut = EMPLOYE.status;
    const appels = simulerApi({
      "GET /staff/employees/e-1": () => ({
        corps: { ...EMPLOYE, status: statut },
      }),
      "GET /staff/employees/e-1/contracts": { corps: { items: [CONTRAT] } },
      "GET /staff/teachers/t-1/workload": {
        corps: {
          ...CHARGE,
          homerooms: [
            {
              assignment_id: "h-a",
              class: { id: "cl-a", display_name: "1re Électronique A" },
              start_date: "2026-09-07",
              end_date: null,
              status: "active",
              version: 1,
            },
          ],
        },
      },
      "GET /staff/employees/e-1/status-impact": {
        corps: { ...EFFETS, to: "on_leave", courses: [], homerooms: [] },
      },
      "POST /staff/employees/e-1/status": () => {
        statut = "on_leave";
        return { corps: { ...EMPLOYE, status: statut } };
      },
      "GET /staff/teachers": enPage([enseignant("t-3", "Mwamba Joël")]),
      "POST /staff/replacements": {
        statut: 201,
        corps: { items: [REMPLACEMENT], warnings: [] },
      },
      ...reponses,
    });
    rendreEcran(<EcranFicheEmploye id="e-1" />, {
      url: "/personnel/e-1",
      session: { permissions },
    });
    return () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/staff/replacements");
  }

  async function mettreEnConge(user: UserEvent) {
    await choisirDansLeMenu(
      user,
      "Changer le statut de Kalala Grâce",
      "Mettre en congé",
    );
    const dialogue = await screen.findByRole("dialog", {
      name: /en congé/,
    });
    const annonce = dialogue.textContent;
    await user.click(
      await within(dialogue).findByRole("button", { name: "Mettre en congé" }),
    );
    return annonce;
  }

  it("propose aussitôt de confier toutes ses classes et tous ses cours", async () => {
    const user = clavier();
    const envois = ouvrirFiche([...PERMISSIONS, "assignment.manage"]);
    expect(await mettreEnConge(user)).toContain(
      "Vous pourrez aussitôt confier ses éventuels cours à un remplaçant.",
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Remplacer Kalala Grâce",
    });
    const coches = within(panneau).getAllByRole("checkbox");
    expect(coches).toHaveLength(2);
    for (const coche of coches) expect(coche).toBeChecked();
    expect(within(panneau).getByLabelText("Motif")).toHaveValue("Congé");
    await user.click(within(panneau).getByRole("combobox", { name: /Remplaçant/ }));
    await user.click(await screen.findByRole("option", { name: /Mwamba Joël/ }));
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer le remplacement",
      }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      courses: ["cs-1"],
      homerooms: ["cl-a"],
      reason: "Congé",
    });
  });

  it("ne le promet ni ne le propose à qui ne gère pas les affectations", async () => {
    const user = clavier();
    ouvrirFiche(PERMISSIONS);
    expect(await mettreEnConge(user)).not.toContain("remplaçant");
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("ne garde rien en attente quand l'enseignant ne tient aucun cours", async () => {
    const user = clavier();
    let charge: Charge = { ...CHARGE, courses: [], alerts: [] };
    ouvrirFiche([...PERMISSIONS, "assignment.manage"], {
      "GET /staff/teachers/t-1/workload": () => ({ corps: charge }),
      "GET /staff/functions": { corps: { items: [] } },
      "PUT /staff/employees/e-1": { corps: EMPLOYE },
    });
    await mettreEnConge(user);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    // Un cours lui est confié plus tard, puis la page se relit : aucun panneau ne s'ouvre.
    charge = CHARGE;
    await user.click(screen.getByRole("button", { name: "Modifier la fiche" }));
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer la fiche" }),
    );
    expect(
      await screen.findByRole("table", {
        name: "Cours confiés à Kalala Grâce",
      }),
    ).toHaveTextContent("Mathématiques");
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("dit que ses cours n'ont pas pu être relus, au lieu de ne rien proposer", async () => {
    const user = clavier();
    const erreur = vi.spyOn(toast, "error");
    ouvrirFiche([...PERMISSIONS, "assignment.manage"], {
      "GET /staff/teachers/t-1/workload": {
        statut: 500,
        corps: { code: "INTERNAL_ERROR", message: "Une erreur est survenue." },
      },
    });
    await mettreEnConge(user);
    await waitFor(() =>
      expect(erreur).toHaveBeenCalledWith(
        "Ses cours n'ont pas pu être relus.",
        expect.anything(),
      ),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("annonce au retour les remplacements qui s'arrêtent", async () => {
    const user = clavier();
    ouvrirFiche([...PERMISSIONS, "assignment.manage"], {
      "GET /staff/employees/e-1": {
        corps: { ...EMPLOYE, status: "on_leave" },
      },
      "GET /staff/employees/e-1/status-impact": {
        corps: {
          ...EFFETS,
          from: "on_leave",
          to: "active",
          courses: [],
          homerooms: [],
          contracts: [],
          contract_count: 0,
          replacements: [REMPLACEMENT],
        },
      },
    });
    await user.click(
      await screen.findByRole("button", {
        name: "Changer le statut de Kalala Grâce",
      }),
    );
    const retour = (await screen.findAllByRole("menuitem"))[0]!;
    await user.click(retour);
    const dialogue = await screen.findByRole("dialog");
    expect(
      await within(dialogue).findByRole("list", { name: "Ce qui va changer" }),
    ).toHaveTextContent(
      "Mathématiques, 1re Électronique A : le remplacement par Mwamba Joël du 02/11/2026 au 13/11/2026 s'arrête",
    );
  });
});
