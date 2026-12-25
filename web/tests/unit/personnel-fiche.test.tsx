import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranFicheEmploye } from "@/features/personnel/ecran-fiche";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { CHARGE, CONTRAT, EFFETS, EMPLOYE } from "./personnel-jeu";

const DIRECTION = [
  "employee.read",
  "employee.update",
  "employee.archive",
  "contract.read",
  "contract.create",
  "contract.update",
  "teacher.read",
  "assignment.manage",
  "user.read",
];
const REVISIONS = "/staff/contracts/c-1/salary-revisions";

function ouvrir(reponses: ReponsesApi = {}, permissions = DIRECTION) {
  const appels = simulerApi({
    "GET /staff/employees/e-1": { corps: EMPLOYE },
    "GET /staff/employees/e-1/contracts": { corps: { items: [CONTRAT] } },
    "GET /staff/teachers/t-1/workload": { corps: CHARGE },
    "GET /staff/functions": { corps: { items: [] } },
    ...reponses,
  });
  rendreEcran(<EcranFicheEmploye id="e-1" />, {
    url: "/personnel/e-1",
    session: { permissions },
  });
  return (chemin: string, methode = "POST") =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.chemin === chemin && appel.methode === methode);
}

afterEach(() => vi.unstubAllGlobals());

describe("fiche d'un employé", () => {
  it("réunit identité, contrat, charge et compte", async () => {
    ouvrir();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Kalala Grâce" }),
    ).toBeInTheDocument();
    const contrats = await screen.findByRole("table", {
      name: "Contrats de Kalala Grâce",
    });
    expect(contrats).toHaveTextContent(/520,50\s?USD/);
    expect(screen.getByText("grace@ecole.test")).toBeInTheDocument();
    expect(await screen.findByText("22,5 h")).toBeInTheDocument();
    expect(
      screen.getByText("2,5 h de plus que le contrat."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("22,5 h confiées pour 20 h au contrat."),
    ).toBeInTheDocument();
  });

  it("dit que les salaires sont réservés quand l'API ne les rend pas", async () => {
    const { base_salary, current_salary, ...sansMontant } = CONTRAT;
    expect(base_salary && current_salary).toBeTruthy();
    ouvrir({
      "GET /staff/employees/e-1/contracts": {
        corps: { items: [{ ...sansMontant, salary_visible: false }] },
      },
    });
    const contrats = await screen.findByRole("table", {
      name: "Contrats de Kalala Grâce",
    });
    expect(contrats).not.toHaveTextContent("Salaire");
    expect(
      screen.getByText("Les salaires ne sont pas visibles avec votre rôle."),
    ).toBeInTheDocument();
  });

  it("annonce les conséquences d'une suspension avant de la confirmer", async () => {
    const user = userEvent.setup();
    const appels = ouvrir({
      "GET /staff/employees/e-1/status-impact": { corps: EFFETS },
      "POST /staff/employees/e-1/status": {
        corps: { ...EMPLOYE, status: "suspended" },
      },
    });
    await user.click(
      await screen.findByRole("button", {
        name: "Changer le statut de Kalala Grâce",
      }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Suspendre" }));
    const dialogue = await screen.findByRole("dialog", {
      name: "Suspendre Kalala Grâce ?",
    });
    const effets = await within(dialogue).findByRole("list", {
      name: "Ce qui va changer",
    });
    expect(effets).toHaveTextContent(
      "Mathématiques, 1re Électronique A : cours suspendu, à confier à quelqu'un",
    );
    expect(effets).toHaveTextContent(
      "1re Électronique B : la classe n'aura plus de titulaire",
    );
    expect(effets).toHaveTextContent(
      "grace@ecole.test : accès coupé, 2 sessions fermées",
    );

    // Le motif est obligatoire : rien ne part sans lui.
    const confirmer = within(dialogue).getByRole("button", {
      name: "Suspendre",
    });
    await user.click(confirmer);
    expect(
      await within(dialogue).findAllByText("Indiquez le motif."),
    ).not.toHaveLength(0);
    expect(appels("/staff/employees/e-1/status")).toHaveLength(0);

    await user.type(within(dialogue).getByLabelText("Motif"), "Enquête interne");
    await user.click(confirmer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(appels("/staff/employees/e-1/status")[0]!.corps).toMatchObject({
      status: "suspended",
      reason: "Enquête interne",
      version: 7,
    });
  });

  it("garde la saisie et explique quand la fiche a changé entre-temps", async () => {
    const user = userEvent.setup();
    ouvrir({
      "PUT /staff/employees/e-1": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message:
            "Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.",
        },
      },
    });
    await user.click(await screen.findByRole("button", { name: "Modifier la fiche" }));
    const panneau = await screen.findByRole("dialog", {
      name: "Modifier la fiche",
    });
    const fonction = within(panneau).getByLabelText("Fonction");
    await user.clear(fonction);
    await user.type(fonction, "Préfète");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer la fiche" }),
    );
    expect(
      await within(panneau).findByText(/a été modifié entre-temps/),
    ).toBeInTheDocument();
    expect(fonction).toHaveValue("Préfète");
  });

  it("demande une confirmation explicite pour réviser une période payée", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      {
        [`POST ${REVISIONS}`]: ({ corps }) =>
          (corps as { retroactive?: boolean }).retroactive
            ? {
                statut: 201,
                corps: {
                  effective_date: "2026-11-01",
                  runs_to_correct: [{ period_label: "Novembre 2026" }],
                },
              }
            : {
                statut: 409,
                corps: {
                  code: "SALARY_PERIOD_PAID",
                  message:
                    "La paie est déjà versée jusqu'au 30/11/2026. Confirmez une révision rétroactive : un cycle de paie correctif versera l'écart.",
                },
              },
      },
      ["employee.read", "contract.read", "salary.read", "salary.manage"],
    );
    // Le menu existe aussi dans la liste du téléphone, masquée au bureau.
    const contrats = await screen.findByRole("table", {
      name: "Contrats de Kalala Grâce",
    });
    await user.click(
      within(contrats).getByRole("button", { name: /^Actions pour le contrat/ }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Réviser le salaire" }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Réviser le salaire",
    });
    await user.type(
      within(panneau).getByLabelText("Nouveau salaire de base mensuel"),
      "600",
    );
    await user.type(within(panneau).getByLabelText("Motif"), "Ancienneté");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer la révision" }),
    );
    const confirmation = await screen.findByRole("alertdialog", {
      name: "Réviser une période déjà payée ?",
    });
    expect(confirmation).toHaveTextContent("cycle de paie correctif");
    await user.click(
      within(confirmation).getByRole("button", {
        name: "Réviser rétroactivement",
      }),
    );
    await waitFor(() => expect(appels(REVISIONS)).toHaveLength(2));
    expect(appels(REVISIONS)[1]!.corps).toMatchObject({
      base_salary_minor: 60_000,
      reason: "Ancienneté",
      retroactive: true,
    });
  });

  it("n'offre aucune action à qui peut seulement lire", async () => {
    ouvrir({}, ["employee.read"]);
    await screen.findByRole("heading", { level: 1, name: "Kalala Grâce" });
    for (const nom of [/Modifier/, /Changer le statut/, /Détacher/, /Ajouter/]) {
      expect(screen.queryByRole("button", { name: nom })).not.toBeInTheDocument();
    }
    expect(screen.queryByText("Contrats")).not.toBeInTheDocument();
  });
});
