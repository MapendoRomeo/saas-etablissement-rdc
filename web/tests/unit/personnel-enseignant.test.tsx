import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MesCoordonnees } from "@/features/compte/mes-coordonnees";
import { MonCompte } from "@/features/compte/mon-compte";
import { EcranFicheEnseignant } from "@/features/personnel/ecran-enseignant";
import { EcranFicheEmploye } from "@/features/personnel/ecran-fiche";
import { EcranMonService } from "@/features/personnel/mon-service";
import type {
  Charge,
  Enseignant,
  LigneHistorique,
} from "@/features/personnel/types";
import { entreesCompte } from "@/lib/navigation/plan";
import type { Session } from "@/lib/session/types";
import {
  rendreEcran,
  sessionDeTest,
  simulerApi,
  type ReponsesApi,
} from "../aide/ecran";
import { CHARGE, EMPLOYE, REMPLACEMENT, enseignant } from "./personnel-jeu";

const DIRECTION = [
  "teacher.read",
  "teacher.manage",
  "assignment.manage",
  "user.read",
  "user.create",
];

/** Elle donne des cours sans être employée : bénévole ou intervenante. */
const BENEVOLE = enseignant("t-1", "Ilunga Sara", {
  employee: null,
  has_account: false,
  account: null,
  invitation: null,
});

function suivre(appels: ReturnType<typeof simulerApi>) {
  return () =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode !== "GET")
      .map(({ methode, chemin, corps }) => ({ methode, chemin, corps }));
}

function ouvrir(
  profil: Enseignant,
  reponses: ReponsesApi = {},
  permissions = DIRECTION,
) {
  const envois = suivre(
    simulerApi({
      "GET /staff/teachers/t-1": { corps: profil },
      "GET /staff/teachers/t-1/workload": { corps: CHARGE },
      ...reponses,
    }),
  );
  rendreEcran(<EcranFicheEnseignant id="t-1" />, {
    url: "/personnel/enseignants/t-1",
    session: { permissions },
  });
  return envois;
}

const compteDe = () =>
  screen.findByRole("region", { name: "Compte de connexion" });

afterEach(() => vi.unstubAllGlobals());

describe("compte d'un enseignant sans fiche d'employé", () => {
  it("s'invite depuis sa fiche, sans annoncer un e-mail qui n'est pas parti", async () => {
    const user = userEvent.setup({ delay: null });
    const envois = ouvrir(BENEVOLE, {
      "POST /staff/teachers/t-1/invitation": {
        statut: 201,
        corps: { ...BENEVOLE, invitation_email_sent: false },
      },
    });
    await user.click(
      within(await compteDe()).getByRole("button", {
        name: "Inviter par e-mail",
      }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Inviter Ilunga Sara",
    });
    await user.type(
      within(panneau).getByLabelText("Adresse e-mail personnelle"),
      "sara@exemple.cd",
    );
    await user.click(
      within(panneau).getByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(
      await within(panneau).findByText(
        "L'invitation est créée, mais l'e-mail n'est pas parti",
      ),
    ).toBeInTheDocument();
    expect(envois()).toEqual([
      {
        methode: "POST",
        chemin: "/staff/teachers/t-1/invitation",
        corps: { email: "sara@exemple.cd" },
      },
    ]);
  });

  it("montre l'invitation en attente et permet de la renvoyer", async () => {
    ouvrir({
      ...BENEVOLE,
      invitation: {
        email: "sara@exemple.cd",
        expires_at: "2027-01-02T10:00:00Z",
      },
    });
    const section = await compteDe();
    expect(section).toHaveTextContent("sara@exemple.cd");
    expect(section).toHaveTextContent(
      "Invitation en attente jusqu'au 02/01/2027",
    );
    expect(
      within(section).getByRole("button", { name: "Renvoyer l'invitation" }),
    ).toBeInTheDocument();
  });

  it("se rattache à un compte existant, et s'en détache", async () => {
    const user = userEvent.setup({ delay: null });
    let profil: Enseignant = BENEVOLE;
    const compte = {
      user_id: "u-7",
      email: "sara@exemple.cd",
      status: "active",
      active_sessions: 1,
    };
    const envois = ouvrir(BENEVOLE, {
      "GET /staff/teachers/t-1": () => ({ corps: profil }),
      "GET /staff/accounts": {
        corps: {
          items: [
            {
              user_id: "u-7",
              email: "sara@exemple.cd",
              roles: ["Enseignant"],
              linkable: true,
              linked_person: null,
            },
          ],
          page: 1,
          page_size: 25,
          total: 1,
        },
      },
      "POST /staff/teachers/t-1/account": () => {
        profil = { ...BENEVOLE, has_account: true, account: compte };
        return { corps: profil };
      },
      "DELETE /staff/teachers/t-1/account": () => {
        profil = BENEVOLE;
        return { corps: profil };
      },
    });
    await user.click(
      within(await compteDe()).getByRole("button", {
        name: "Rattacher un compte",
      }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Rattacher un compte",
    });
    await user.click(within(panneau).getByRole("combobox", { name: /Compte/ }));
    await user.click(
      await screen.findByRole("option", { name: /sara@exemple.cd/ }),
    );
    await user.click(
      within(panneau).getByRole("button", { name: "Rattacher le compte" }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Détacher le compte" }),
    );
    await user.click(await screen.findByRole("button", { name: "Détacher" }));
    await screen.findByRole("button", { name: "Rattacher un compte" });
    expect(envois().map(({ methode, chemin }) => [methode, chemin])).toEqual([
      ["POST", "/staff/teachers/t-1/account"],
      ["DELETE", "/staff/teachers/t-1/account"],
    ]);
  });

  it("montre à la direction les coordonnées que la personne corrige elle-même", async () => {
    ouvrir({
      ...BENEVOLE,
      contact: { phone: "0810000555", email: null, address: null },
    });
    expect(
      await screen.findByRole("region", { name: "Coordonnées" }),
    ).toHaveTextContent("0810000555");
  });

  it("ne montre ni compte ni coordonnées à qui consulte seulement", async () => {
    const { account, invitation, ...sansCompte } = BENEVOLE;
    expect([account, invitation]).toEqual([null, null]);
    ouvrir(sansCompte, {}, ["teacher.read"]);
    await screen.findByRole("heading", { level: 1, name: "Ilunga Sara" });
    for (const section of ["Compte de connexion", "Coordonnées"]) {
      expect(
        screen.queryByRole("region", { name: section }),
      ).not.toBeInTheDocument();
    }
  });
});

describe("charge et historique d'un enseignant", () => {
  it("compare les heures confiées à l'emploi du temps, cours par cours et au total", async () => {
    ouvrir(enseignant("t-1", "Kalala Grâce"));
    expect(
      await screen.findByText("3 h à l'emploi du temps sur 4 h attendues."),
    ).toBeInTheDocument();
    const cours = screen.getByRole("table", { name: /Cours/ });
    const ligne = within(cours).getAllByRole("row")[1]!;
    expect(ligne).toHaveTextContent("Mathématiques");
    expect(within(ligne).getByText("3 h")).toBeInTheDocument();
    expect(within(ligne).getByText("4 h")).toBeInTheDocument();
  });

  it("dit qui remplace, dans les deux sens", async () => {
    const charge: Charge = {
      ...CHARGE,
      replacements: [
        { ...REMPLACEMENT, role: "replaced" },
        {
          ...REMPLACEMENT,
          id: "r-2",
          role: "substitute",
          subject: null,
          class_subject_id: null,
          replaced: { id: "t-2", display_name: "Ngoy Henri" },
          substitute: REMPLACEMENT.replaced,
          start_date: "2026-12-01",
          end_date: "2026-12-01",
          state: "upcoming",
        },
      ],
    };
    ouvrir(enseignant("t-1", "Kalala Grâce"), {
      "GET /staff/teachers/t-1/workload": { corps: charge },
    });
    const liste = await screen.findByRole("list", { name: "Remplacements" });
    const [premier, second] = within(liste).getAllByRole("listitem");
    expect(premier).toHaveTextContent(
      "Remplacé par Mwamba Joël du 02/11/2026 au 13/11/2026",
    );
    // Un nom et deux dates dépassent la largeur d'un téléphone : la ligne se replie.
    expect(within(premier!).getByText(/Remplacé par/)).toHaveClass(
      "whitespace-normal",
    );
    expect(second).toHaveTextContent("Remplace Ngoy Henri le 01/12/2026");
    expect(second).toHaveTextContent("Titulaire de 1re Électronique A");
    expect(
      within(liste).getByRole("button", {
        name: "Arrêter le remplacement : Mathématiques, 1re Électronique A",
      }),
    ).toBeInTheDocument();
    expect(
      within(liste).getByRole("button", {
        name: "Annuler le remplacement : Titulaire de 1re Électronique A",
      }),
    ).toBeInTheDocument();
  });

  it("remplace d'un geste tout ce que tient l'enseignant", async () => {
    const user = userEvent.setup({ delay: null });
    ouvrir(enseignant("t-1", "Kalala Grâce"), {
      "GET /staff/teachers/t-1/workload": {
        corps: {
          ...CHARGE,
          homerooms: [
            {
              assignment_id: "h-1",
              class: { id: "cl-b", display_name: "1re Électronique B" },
              start_date: "2026-09-07",
              end_date: null,
              status: "active",
              version: 1,
            },
          ],
        },
      },
      "GET /staff/teachers": { corps: { items: [], total: 0 } },
    });
    await user.click(
      await screen.findByRole("button", { name: "Remplacer pour une période" }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Remplacer Kalala Grâce",
    });
    expect(
      within(panneau)
        .getAllByRole("checkbox", { checked: true })
        .map((case_) => case_.closest("label")?.textContent),
    ).toEqual([
      "Titulaire de 1re Électronique B",
      "Mathématiques, 1re Électronique A",
    ]);
  });

  it("se lit année par année, remplacements compris", async () => {
    const user = userEvent.setup({ delay: null });
    const ligne = (partiel: Partial<LigneHistorique>): LigneHistorique => ({
      kind: "course",
      id: "x",
      year: { id: "a-2026", name: "2026-2027" },
      class: { id: "cl-a", display_name: "1re Électronique A" },
      subject: { id: "s-1", name: "Mathématiques" },
      other: null,
      start_date: "2026-09-07",
      end_date: null,
      status: "active",
      ...partiel,
    });
    ouvrir(enseignant("t-1", "Kalala Grâce"), {
      "GET /staff/teachers/t-1/history": {
        corps: {
          items: [
            ligne({}),
            ligne({
              kind: "replaced",
              id: "r-1",
              other: { id: "t-3", display_name: "Mwamba Joël" },
              start_date: "2026-11-02",
              end_date: "2026-11-13",
              status: "dated",
            }),
            ligne({
              kind: "homeroom",
              id: "h-1",
              year: { id: "a-2025", name: "2025-2026" },
              subject: null,
              start_date: "2025-09-01",
              end_date: "2026-07-02",
              status: "ended",
            }),
          ],
          page: 1,
          page_size: 50,
          total: 3,
        },
      },
    });
    await user.click(await screen.findByRole("button", { name: "Historique" }));
    const panneau = await screen.findByRole("dialog", { name: "Historique" });
    const recente = await within(panneau).findByRole("region", {
      name: "Année 2026-2027",
    });
    const [cours, remplace] = within(recente).getAllByRole("listitem");
    expect(cours).toHaveTextContent("Mathématiques, 1re Électronique A");
    expect(cours).toHaveTextContent("En cours");
    expect(remplace).toHaveTextContent("Remplacé par Mwamba Joël");
    expect(remplace).toHaveTextContent("Du 02/11/2026 au 13/11/2026");
    const ancienne = within(panneau).getByRole("region", {
      name: "Année 2025-2026",
    });
    expect(ancienne).toHaveTextContent("Titulaire de 1re Électronique A");
    expect(ancienne).toHaveTextContent("Terminé");
  });
});

describe("mon service", () => {
  const AUCUN_PROFIL = {
    teacher_id: null,
    student_id: null,
    guardian_id: null,
    employee_id: null,
  };
  const session = {
    permissions: [],
    profiles: { ...AUCUN_PROFIL, teacher_id: "t-1" },
  };

  it("montre à l'enseignant ses classes, ses cours et ses heures, sans rien lui faire gérer", async () => {
    simulerApi({
      "GET /staff/me/workload": {
        corps: {
          ...CHARGE,
          homerooms: [
            {
              assignment_id: "h-1",
              class: { id: "cl-b", display_name: "1re Électronique B" },
              start_date: "2026-09-07",
              end_date: null,
              status: "active",
              version: 1,
            },
          ],
          replacements: [{ ...REMPLACEMENT, role: "replaced" }],
        },
      },
    });
    rendreEcran(<EcranMonService />, { url: "/compte/service", session });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Mon service" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("22,5 h")).toBeInTheDocument();
    expect(
      screen.getByRole("region", { name: "Titulaire de" }),
    ).toHaveTextContent("1re Électronique B");
    expect(screen.getByRole("table", { name: "Mes cours" })).toHaveTextContent(
      "Mathématiques",
    );
    expect(
      screen.getByRole("list", { name: "Remplacements" }),
    ).toHaveTextContent("Remplacé par Mwamba Joël");
    for (const geste of [/Actions/, /Arrêter/, /Retirer/, /Remplacer/]) {
      expect(
        screen.queryByRole("button", { name: geste }),
      ).not.toBeInTheDocument();
    }
  });

  it("s'ouvre depuis Mon compte et son menu, pour un enseignant seulement", async () => {
    const chemins = (profils: Partial<Session["profiles"]>) =>
      entreesCompte(
        sessionDeTest({ profiles: { ...AUCUN_PROFIL, ...profils } }),
      ).map(({ href }) => href);
    expect(chemins({ teacher_id: "t-1" })).toContain("/compte/service");
    expect(chemins({ employee_id: "e-1" })).not.toContain("/compte/service");

    simulerApi({
      "GET /staff/me/contact": {
        corps: { phone: null, email: null, address: null, version: 1 },
      },
      "GET /api/auth/mfa": {
        corps: {
          mfa_enabled: false,
          mfa_required: false,
          recovery_codes_remaining: 0,
        },
      },
      "GET /api/auth/session": {
        corps: { user_id: "u-1", email: "direction@ecole.test", memberships: [] },
      },
      "GET /api/auth/sessions": { corps: { sessions: [] } },
    });
    rendreEcran(<MonCompte />, { url: "/compte", session });
    expect(
      await screen.findByRole("link", { name: "Mon service" }),
    ).toHaveAttribute("href", "/compte/service");
    cleanup();
    rendreEcran(<MonCompte />, {
      url: "/compte",
      session: { permissions: [], profiles: AUCUN_PROFIL },
    });
    await screen.findByRole("heading", { level: 1, name: /Mon compte/ });
    expect(
      screen.queryByRole("link", { name: "Mon service" }),
    ).not.toBeInTheDocument();
    // Une famille n'a pas non plus de coordonnées professionnelles à corriger.
    expect(
      screen.queryByRole("region", { name: "Mes coordonnées" }),
    ).not.toBeInTheDocument();
  });

  it("dit simplement quand rien ne lui est confié", async () => {
    simulerApi({
      "GET /staff/me/workload": {
        corps: { ...CHARGE, courses: [], homerooms: [], alerts: [] },
      },
    });
    rendreEcran(<EcranMonService />, { url: "/compte/service", session });
    expect(
      await screen.findByText(/Aucun cours ni aucune classe ne vous est confié/),
    ).toBeInTheDocument();
  });
});

describe("mes coordonnées", () => {
  const MIENNES = {
    phone: "+243 810 000 001",
    email: null,
    address: "3, avenue des Écoles",
    version: 4,
  };

  it("corrige téléphone, e-mail de contact et adresse, et rien d'autre", async () => {
    const user = userEvent.setup({ delay: null });
    let actuelles: typeof MIENNES = MIENNES;
    const envois = suivre(
      simulerApi({
        "GET /staff/me/contact": () => ({ corps: actuelles }),
        "PUT /staff/me/contact": ({ corps }) => {
          actuelles = { ...(corps as typeof MIENNES), version: 5 };
          return { corps: actuelles };
        },
      }),
    );
    rendreEcran(<MesCoordonnees />);
    const section = await screen.findByRole("region", {
      name: "Mes coordonnées",
    });
    expect(
      await within(section).findByText("+243 810 000 001"),
    ).toBeInTheDocument();
    await user.click(
      within(section).getByRole("button", {
        name: "Modifier mes coordonnées",
      }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Mes coordonnées",
    });
    expect(within(panneau).getAllByRole("textbox")).toHaveLength(3);
    const telephone = within(panneau).getByLabelText(/Téléphone/);
    await user.clear(telephone);
    await user.type(telephone, "0810000777");
    await user.click(
      within(panneau).getByRole("button", {
        name: "Enregistrer mes coordonnées",
      }),
    );
    await waitFor(() =>
      expect(envois()).toEqual([
        {
          methode: "PUT",
          chemin: "/staff/me/contact",
          corps: {
            phone: "0810000777",
            email: null,
            address: "3, avenue des Écoles",
            version: 4,
          },
        },
      ]),
    );
    expect(await within(section).findByText("0810000777")).toBeInTheDocument();
  });
});

describe("numéro, lieu de naissance et nationalité d'un employé", () => {
  it("se corrigent sur sa fiche, et un numéro déjà pris s'explique", async () => {
    const user = userEvent.setup({ delay: null });
    const envois = suivre(
      simulerApi({
        "GET /staff/employees/e-1": { corps: { ...EMPLOYE, teacher: null } },
        "GET /staff/functions": { corps: { items: [] } },
        "PUT /staff/employees/e-1": {
          statut: 409,
          corps: {
            code: "EMPLOYEE_NUMBER_TAKEN",
            message: "Ce numéro est déjà attribué.",
            details: ["employee_number : Ce numéro est déjà attribué."],
          },
        },
      }),
    );
    rendreEcran(<EcranFicheEmploye id="e-1" />, {
      url: "/personnel/e-1",
      session: { permissions: ["employee.read", "employee.update"] },
    });
    expect(await screen.findByText("Likasi")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Modifier la fiche" }));
    const panneau = await screen.findByRole("dialog", {
      name: "Modifier la fiche",
    });
    const numero = within(panneau).getByLabelText("Numéro d'employé");
    await user.clear(numero);
    await user.type(numero, "ENS-12");
    const lieu = within(panneau).getByLabelText(/Lieu de naissance/);
    await user.clear(lieu);
    await user.type(lieu, "Kananga");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer la fiche" }),
    );
    expect(
      (await within(panneau).findAllByText(/Ce numéro est déjà attribué/)).length,
    ).toBeGreaterThan(0);
    expect(envois()[0]!.corps).toMatchObject({
      employee_number: "ENS-12",
      birth_place: "Kananga",
      nationality: "Congolaise",
      version: 7,
    });
    expect(numero).toHaveValue("ENS-12");
  });
});
