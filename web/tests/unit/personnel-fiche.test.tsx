import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MoisDePaie } from "@/features/paie/types";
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
  it("n'ouvre les documents d'un contrat qu'à qui voit les salaires", async () => {
    const user = userEvent.setup();
    const menu = async (permissions: string[]) => {
      ouvrir(
        {
          "GET /documents": {
            corps: { items: [], page: 1, page_size: 100, total: 0 },
          },
        },
        ["employee.read", "contract.read", "document.read", ...permissions],
      );
      const contrats = await screen.findByRole("table", {
        name: "Contrats de Kalala Grâce",
      });
      const bouton = within(contrats).queryByRole("button", {
        name: /^Actions pour le contrat/,
      });
      if (bouton) await user.click(bouton);
    };
    await menu(["contract.update"]);
    expect(
      await screen.findByRole("menuitem", { name: "Terminer le contrat" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("menuitem", { name: "Documents du contrat" }),
    ).not.toBeInTheDocument();
    cleanup();

    await menu(["salary.read"]);
    await user.click(
      await screen.findByRole("menuitem", { name: "Documents du contrat" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Documents du contrat",
    });
    expect(
      await within(feuille).findByRole("region", {
        name: "Contrat signé et avenants",
      }),
    ).toBeInTheDocument();
  });

  it("retrouve ses fiches de paie émises, pour qui voit les salaires", async () => {
    const user = userEvent.setup();
    URL.createObjectURL = () => "blob:fiche";
    URL.revokeObjectURL = () => undefined;
    const LISTE = "/payroll/employees/e-1/payslips";
    const reponses: ReponsesApi = {
      [`GET ${LISTE}`]: {
        corps: {
          items: [1, 2, 3, 4, 5, 6, 7].map((mois) => ({
            id: `f-${mois}`,
            number: `FDP-2026-0000${mois}`,
            period_label: `mois ${mois}`,
            currency: "USD",
            gross_minor: 60_000,
            net_minor: 52_050,
            payment_status: mois === 7 ? "cancelled" : "paid",
            payment_date: null,
            correction: false,
            generated_at: `2026-0${mois}-28T08:00:00Z`,
          })),
          page: 1,
          page_size: 100,
          total: 7,
        },
      },
      "GET /payroll/payslips/f-7/pdf": () => new Response("%PDF-1.7"),
      "GET /payroll/employees/e-1/history": {
        corps: { items: [], page: 1, page_size: 12, total: 0 },
      },
    };
    const lus = ouvrir(reponses, [...DIRECTION, "payroll.read"]);
    await screen.findByRole("heading", { level: 1, name: "Kalala Grâce" });
    expect(lus(LISTE, "GET")).toHaveLength(0);
    cleanup();

    ouvrir(reponses, ["employee.read", "payroll.read", "salary.read"]);
    const fiches = () =>
      screen
        .getAllByRole("button", { name: /^Ouvrir Fiche de paie/ })
        .map(({ textContent }) => textContent);
    // Les cinq dernières d'abord ; le reste sur demande.
    expect(
      await screen.findByRole("button", { name: "Ouvrir Fiche de paie, mois 7" }),
    ).toBeInTheDocument();
    expect(fiches()).toEqual(
      [7, 6, 5, 4, 3].map((mois) => `Fiche de paie, mois ${mois}`),
    );
    expect(
      screen.getByText(/520,50\s?USD net · paie annulée/),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tout afficher (7)" }));
    expect(fiches()).toHaveLength(7);
    await user.click(
      screen.getByRole("button", { name: "Ouvrir Fiche de paie, mois 7" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Fiche de paie, mois 7",
    });
    expect(
      await within(feuille).findByTitle("Fiche de paie, mois 7"),
    ).toHaveAttribute("src", "blob:fiche");
  });

  it("raconte sa paie mois par mois, avec les changements de contrat et de salaire", async () => {
    const user = userEvent.setup();
    const HISTORIQUE = "/payroll/employees/e-1/history";
    const paye = (partiel: Partial<MoisDePaie["pays"][number]> = {}) => ({
      run_id: "c-12",
      period_label: "Décembre 2026",
      correction: false,
      payslip_id: "f-12",
      number: "FDP-2026-00012",
      payment_status: "paid" as const,
      payment_date: "2026-12-28",
      contract_type: "CDI",
      contract_start: "2024-09-02",
      currency: "USD" as const,
      base_salary_minor: 60_000,
      gross_minor: 60_000,
      deductions_minor: 3_000,
      advances_minor: 5_000,
      already_settled_minor: 0,
      overpaid_minor: 0,
      net_minor: 52_000,
      paid_currency: "CDF" as const,
      paid_minor: 1_461_200,
      ...partiel,
    });
    const mois: MoisDePaie[] = [
      {
        month: "2026-12",
        pays: [
          paye(),
          paye({
            run_id: "c-13",
            correction: true,
            payslip_id: null,
            number: null,
            payment_status: null,
            payment_date: null,
            advances_minor: 0,
            gross_minor: 61_000,
            already_settled_minor: 57_000,
            net_minor: 1_000,
            paid_currency: "USD",
            paid_minor: 1_000,
          }),
        ],
        changes: [
          {
            kind: "salary_changed",
            date: "2026-12-01",
            contract_type: "CDI",
            currency: "USD",
            from_minor: 50_000,
            to_minor: 60_000,
            reason: "Ancienneté",
          },
        ],
      },
      {
        month: "2024-08",
        pays: [
          paye({
            run_id: "c-1",
            payslip_id: "f-1",
            number: "FDP-2024-00001",
            payment_status: "cancelled",
            contract_type: null,
            contract_start: null,
            paid_currency: "USD",
          }),
        ],
        changes: [
          {
            kind: "contract_ended",
            date: "2024-08-31",
            contract_type: "Vacation",
            currency: "USD",
            from_minor: null,
            to_minor: null,
            reason: null,
          },
        ],
      },
    ];
    const reponses: ReponsesApi = {
      [`GET ${HISTORIQUE}`]: ({ recherche }) => ({
        corps: {
          items: recherche.get("page") === "2" ? [mois[1]] : [mois[0]],
          page: Number(recherche.get("page")),
          page_size: 12,
          total: 13,
        },
      }),
      "GET /payroll/employees/e-1/payslips": {
        corps: { items: [], page: 1, page_size: 100, total: 0 },
      },
    };
    // Les mêmes droits que les salaires : l'un sans l'autre ne montre rien.
    for (const droit of ["payroll.read", "salary.read"]) {
      const lus = ouvrir(reponses, ["employee.read", droit]);
      await screen.findByRole("heading", { level: 1, name: "Kalala Grâce" });
      expect(lus(HISTORIQUE, "GET")).toHaveLength(0);
      expect(
        screen.queryByRole("region", { name: "Historique de paie" }),
      ).not.toBeInTheDocument();
      cleanup();
    }

    ouvrir(reponses, ["employee.read", "payroll.read", "salary.read"]);
    const section = await screen.findByRole("region", {
      name: "Historique de paie",
    });
    const recent = await within(section).findByRole("listitem");
    expect(
      within(recent).getByRole("heading", { name: "Décembre 2026" }),
    ).toBeInTheDocument();
    expect(recent).toHaveTextContent(
      "Salaire de 500,00 USD à 600,00 USD. Ancienneté (le 01/12/2026)",
    );
    expect(recent).toHaveTextContent(
      "Brut 600,00 USD, retenues et avances −80,00 USD",
    );
    expect(recent).toHaveTextContent(
      "Versée le 28/12/2026, 1 461 200 CDF remis",
    );
    expect(
      within(recent).getByRole("link", { name: "Paie, fiche FDP-2026-00012" }),
    ).toHaveAttribute("href", "/personnel/paie/fiches/f-12");
    // Approuvée sans être versée : pas encore de fiche, on mène au cycle.
    expect(
      within(recent).getByRole("link", { name: "Paie corrective" }),
    ).toHaveAttribute("href", "/personnel/paie/c-13");
    // Le correctif ne verse que l'écart : le calcul se relit jusqu'au net.
    expect(recent).toHaveTextContent(
      "Brut 610,00 USD, retenues et avances −30,00 USD, déjà réglé −570,00 USD",
    );
    expect(recent).toHaveTextContent("Approuvée, à verser");

    await user.click(within(section).getByRole("button", { name: "Plus anciens" }));
    const ancien = await within(section).findByRole("heading", {
      name: "Août 2024",
    });
    expect(ancien.closest("li")).toHaveTextContent(
      "Fin du contrat « Vacation » (le 31/08/2024)",
    );
    expect(ancien.closest("li")).toHaveTextContent(
      "Annulée · Versement exceptionnel, sans contrat",
    );
    expect(within(section).getByText("Page 2 sur 2")).toBeInTheDocument();
    expect(
      within(section).getByRole("button", { name: "Plus anciens" }),
    ).toBeDisabled();
  });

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
      "grace@ecole.test : accès coupé, 2 sessions fermées, 1 invitation en attente annulée",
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
