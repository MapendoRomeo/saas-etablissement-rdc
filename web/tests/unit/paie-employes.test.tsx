/** Qui un cycle paie : employés écartés, sommes exceptionnelles, clôture, impression. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranCycle } from "@/features/paie/cycle";
import { EcranCycles } from "@/features/paie/cycles";
import type { Constat, CycleDetail, EmployePaye } from "@/features/paie/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import {
  AUCUNE_VARIABLE,
  KABILA,
  LIGNE,
  NGOY,
  NON,
  OUI,
  cycle,
  page,
  refus,
} from "./paie-jeu";

const SOUS_CONTRAT: EmployePaye = {
  ...KABILA,
  status: "active",
  contract: {
    id: "k-1",
    status: "active",
    start_date: "2024-09-02",
    end_date: null,
    currency: "USD",
    salary_minor: 40_000,
  },
  components_count: 1,
  advances_remaining_minor: 0,
};
const SANS_CONTRAT: EmployePaye = {
  ...SOUS_CONTRAT,
  ...NGOY,
  function_title: "Vacataire",
  contract: null,
};

const PARTI = {
  id: "e-3",
  display_name: "Mutombo Paul",
  employee_number: "EMP-00003",
};

const modifiable = (partiel: Partial<CycleDetail> = {}) =>
  cycle({ actions: { ...cycle().actions, calculate: OUI }, ...partiel });

const constat = (partiel: Partial<Constat>): Constat => ({
  code: "NO_CONTRACT",
  severity: "blocking",
  employee: NGOY,
  message: "Aucun contrat en vigueur en décembre 2026.",
  amounts: null,
  ...partiel,
});

function ouvrir(
  detail: CycleDetail,
  reponses: ReponsesApi = {},
  permissions = ["payroll.read", "salary.read"],
) {
  const appels = simulerApi({
    "GET /payroll/runs/c-1": { corps: detail },
    "GET /payroll/runs/c-1/items": page([LIGNE]),
    "GET /payroll/variables": { corps: AUCUNE_VARIABLE },
    "GET /payroll/employees": page([SOUS_CONTRAT, SANS_CONTRAT]),
    "POST /payroll/runs/c-1/calculate": { corps: detail },
    ...reponses,
  });
  rendreEcran(<EcranCycle id="c-1" />, {
    url: "/personnel/paie/c-1",
    session: { permissions },
  });
  return {
    user: userEvent.setup(),
    appels,
    envois: () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ methode }) => methode === "POST"),
  };
}

async function choisirAction(
  user: ReturnType<typeof userEvent.setup>,
  nom: string,
) {
  await user.click(
    await screen.findByRole("button", { name: "Autres actions sur ce cycle" }),
  );
  await user.click(await screen.findByRole("menuitem", { name: nom }));
}

afterEach(() => vi.unstubAllGlobals());

describe("employés écartés", () => {
  it("écarte n'importe qui, chacun avec son motif, sans perdre les précédents", async () => {
    const mutombo = { id: "e-3", display_name: "Mutombo Paul", employee_number: "EMP-3" };
    const { user, appels, envois } = ouvrir(
      modifiable({
        exclusions: [
          {
            employee: mutombo,
            reason: "Congé sans solde",
            excluded_by: { user_id: "u-9", label: "Grâce Kalala" },
          },
        ],
      }),
      {
        "GET /payroll/employees": page([
          SOUS_CONTRAT,
          SANS_CONTRAT,
          { ...SOUS_CONTRAT, ...mutombo },
        ]),
      },
    );
    await choisirAction(user, "Écarter des employés…");
    const feuille = await screen.findByRole("dialog", {
      name: "Écarter des employés de ce cycle",
    });
    const envoyer = within(feuille).getByRole("button", { name: /et recalculer$/ });
    expect(envoyer, "personne n'est choisi").toBeDisabled();
    await user.click(
      await within(feuille).findByRole("checkbox", { name: "Kabila Aline" }),
    );
    expect(
      within(feuille).queryByRole("checkbox", { name: "Mutombo Paul" }),
      "déjà écarté",
    ).not.toBeInTheDocument();
    const lu = appels.mock.calls.find(
      ([a]) => a.chemin === "/payroll/employees",
    )![0];
    expect(lu.recherche.get("month")).toBe("2026-12");
    await user.click(envoyer);
    const motif = within(feuille).getByLabelText("Motif, Kabila Aline");
    await waitFor(() =>
      expect(motif).toHaveAccessibleDescription(/^Expliquez en quelques mots/),
    );
    await user.type(
      motif,
      "Payée par un autre établissement",
    );
    await user.click(envoyer);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(envois().map(({ corps }) => corps)).toEqual([
      {
        version: 4,
        exclusions: [
          { employee_id: "e-3", reason: "Congé sans solde" },
          { employee_id: "e-1", reason: "Payée par un autre établissement" },
        ],
      },
    ]);
  });

  it("écarte depuis la paie d'un employé, tant que le cycle se modifie", async () => {
    const { user } = ouvrir(modifiable());
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    const detail = await screen.findByRole("dialog", { name: "Kabila Aline" });
    await user.click(
      within(detail).getByRole("button", { name: "Écarter de ce cycle…" }),
    );
    expect(
      await screen.findByRole("dialog", {
        name: "Écarter Kabila Aline de ce cycle",
      }),
    ).toBeInTheDocument();
  });

  it("dit, dans un correctif, que ce qui est déjà versé reste à l'employé", async () => {
    const { user } = ouvrir(modifiable({ corrects_run_id: "c-0" }));
    await choisirAction(user, "Écarter des employés…");
    const feuille = await screen.findByRole("dialog");
    expect(feuille).toHaveTextContent("ce qu'ils ont déjà reçu leur reste");
    expect(feuille).not.toHaveTextContent("Ils ne seront pas payés");
    await user.click(within(feuille).getByRole("button", { name: "Annuler" }));
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    await user.click(
      await screen.findByRole("button", { name: "Écarter de ce cycle…" }),
    );
    expect(
      await screen.findByRole("dialog", {
        name: "Écarter Kabila Aline de ce cycle",
      }),
    ).toHaveTextContent("ce qu'il a déjà reçu lui reste");
  });

  it("donne le bouton avec le conseil pour un employé suspendu", async () => {
    const { user, envois } = ouvrir(
      modifiable({
        findings: [
          constat({
            code: "EMPLOYEE_SUSPENDED",
            severity: "warning",
            employee: KABILA,
            message:
              "Son contrat est suspendu : écartez-le de ce cycle s'il ne doit pas être payé.",
          }),
        ],
        warning_count: 1,
      }),
    );
    await user.click(
      await screen.findByRole("button", {
        name: "Écarter Kabila Aline de ce cycle",
      }),
    );
    const dialogue = await screen.findByRole("dialog");
    await user.type(within(dialogue).getByLabelText("Motif"), "Suspendue");
    await user.click(
      within(dialogue).getByRole("button", { name: "Écarter et recalculer" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      exclusions: [{ employee_id: "e-1", reason: "Suspendue" }],
    });
  });

  it("choisit qui payer dès la préparation du cycle", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/runs": page([]),
      "GET /payroll/variables": { corps: AUCUNE_VARIABLE },
      "GET /payroll/employees": page([SOUS_CONTRAT, SANS_CONTRAT]),
      "POST /payroll/runs": { statut: 201, corps: cycle() },
    });
    rendreEcran(<EcranCycles />, {
      url: "/personnel/paie",
      session: { permissions: ["payroll.read", "payroll.create"] },
    });
    await user.click(
      (await screen.findAllByRole("button", { name: "Préparer un cycle" }))[0]!,
    );
    const feuille = await screen.findByRole("dialog");
    // La règle des trois personnes, et ce que peut une petite école.
    expect(
      within(feuille).getByText(/Trois personnes différentes interviennent/),
    ).toHaveTextContent(
      /vous pourrez le verser vous-même avec un motif, signalé à son propriétaire ; jamais l'approuver/,
    );
    expect(within(feuille).queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("switch", {
        name: "Ne pas payer tout le personnel",
      }),
    );
    await user.click(
      await within(feuille).findByRole("checkbox", { name: "Ngoy Henri" }),
    );
    await user.type(
      within(feuille).getByLabelText("Motif, Ngoy Henri"),
      "Bénévole",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Préparer le cycle" }),
    );
    const envoi = () =>
      appels.mock.calls.find(([a]) => a.methode === "POST")?.[0];
    await waitFor(() => expect(envoi()).toBeDefined());
    expect(envoi()!.corps).toMatchObject({
      exclusions: [{ employee_id: "e-2", reason: "Bénévole" }],
    });
  });
});

describe("somme exceptionnelle", () => {
  it("part de l'anomalie, exige un motif et n'envoie que cette somme", async () => {
    const { user, envois } = ouvrir(
      modifiable({ findings: [constat({})], blocking_count: 1 }),
    );
    await user.click(
      await screen.findByRole("button", {
        name: "Verser une somme exceptionnelle à Ngoy Henri",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Verser une somme exceptionnelle",
    });
    expect(feuille).toHaveTextContent("Ngoy Henri n'a pas de contrat ce mois-là.");
    await user.type(within(feuille).getByLabelText("Somme à verser"), "75,50");
    const ajouter = within(feuille).getByRole("button", {
      name: "Ajouter et recalculer",
    });
    await user.click(ajouter);
    expect(
      (await within(feuille).findAllByText(/Expliquez en quelques mots/)).length,
    ).toBeGreaterThan(0);
    expect(envois()).toHaveLength(0);
    await user.type(
      within(feuille).getByLabelText("Motif"),
      "Surveillance des examens",
    );
    await user.click(ajouter);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(envois().map(({ corps }) => corps)).toEqual([
      {
        version: 4,
        inclusions: [
          {
            employee_id: "e-2",
            amount_minor: 7_550,
            currency: "USD",
            reason: "Surveillance des examens",
            document_id: null,
          },
        ],
      },
    ]);
  });

  it("se cherche aussi depuis le menu, et dit sous le champ pourquoi elle est refusée", async () => {
    const { user, appels } = ouvrir(modifiable(), {
      "GET /payroll/employees": page([
        SOUS_CONTRAT,
        SANS_CONTRAT,
        { ...SANS_CONTRAT, ...PARTI, status: "terminated" },
      ]),
      "POST /payroll/runs/c-1/calculate": refus(
        "PAYROLL_HAS_CONTRACT",
        "Cette personne a un contrat ce mois-là : ajoutez plutôt une prime à son contrat.",
        422,
        [
          "inclusions.0.employee_id : Cette personne a un contrat ce mois-là : ajoutez plutôt une prime à son contrat.",
        ],
      ),
    });
    await choisirAction(user, "Verser une somme exceptionnelle…");
    const feuille = await screen.findByRole("dialog");
    await user.click(within(feuille).getByRole("combobox", { name: "Personne" }));
    expect(
      (await screen.findAllByRole("option")).map((o) => o.textContent),
    ).toEqual([
      "Kabila Alinesous contrat",
      "Ngoy HenriVacataire",
      "Mutombo Paula quitté l'école",
    ]);
    // Un solde se verse souvent après le départ.
    const lu = appels.mock.calls.find(
      ([a]) => a.chemin === "/payroll/employees",
    )![0];
    expect(lu.recherche.get("include_left")).toBe("true");
    await user.click(screen.getByRole("option", { name: /Kabila Aline/ }));
    await user.click(within(feuille).getByText("CDF"));
    await user.type(within(feuille).getByLabelText("Somme à verser"), "50 000");
    await user.type(within(feuille).getByLabelText("Motif"), "Transport");
    await user.click(
      within(feuille).getByRole("button", { name: "Ajouter et recalculer" }),
    );
    await waitFor(() =>
      expect(
        within(feuille).getByRole("combobox", { name: "Personne" }),
      ).toHaveAccessibleDescription(/ajoutez plutôt une prime/),
    );
  });

  it("demande le total du mois dans un correctif, qui n'en verse que l'écart", async () => {
    const { user } = ouvrir(modifiable({ corrects_run_id: "c-0" }));
    await choisirAction(user, "Verser une somme exceptionnelle…");
    const feuille = await screen.findByRole("dialog");
    // Saisir le seul complément ferait du reste un trop-perçu, donc une dette.
    expect(
      within(feuille).getByLabelText("Somme totale pour ce mois"),
    ).toHaveAccessibleDescription(/seul l'écart part/);
    expect(
      within(feuille).queryByLabelText("Somme à verser"),
    ).not.toBeInTheDocument();
  });

  it("se lit et se retire sur le cycle, avec son auteur", async () => {
    const { user, envois } = ouvrir(
      modifiable({
        exceptional_payments: [
          {
            employee: NGOY,
            amount_minor: 7_550,
            currency: "USD",
            reason: "Surveillance des examens",
            document_id: "d-5",
            included_by: { user_id: "u-9", label: "Grâce Kalala" },
          },
        ],
      }),
    );
    const section = await screen.findByRole("region", {
      name: "Versements exceptionnels (1)",
    });
    expect(section).toHaveTextContent(
      "Sans contrat ce mois-là. Surveillance des examens, par Grâce Kalala",
    );
    expect(within(section).getByText("75,50 USD")).toBeInTheDocument();
    expect(
      within(section).getByRole("button", {
        name: "Ouvrir la pièce du versement exceptionnel de Ngoy Henri",
      }),
    ).toBeInTheDocument();
    await user.click(
      within(section).getByRole("button", {
        name: "Retirer le versement exceptionnel de Ngoy Henri",
      }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toEqual({
      version: 4,
      withdrawn_inclusions: ["e-2"],
    });
  });

  it("ne compte pas de jours sous contrat dans le détail de sa paie", async () => {
    const { user } = ouvrir(modifiable(), {
      "GET /payroll/runs/c-1/items": page([
        { ...LIGNE, contract_id: null, days_covered: 0 },
      ]),
    });
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    expect(
      await screen.findByRole("dialog", { name: "Kabila Aline" }),
    ).not.toHaveTextContent("jours sous contrat");
  });

  it("se retire depuis l'anomalie quand un contrat couvre désormais le mois", async () => {
    const { user, envois } = ouvrir(
      modifiable({
        findings: [
          constat({
            code: "EXCEPTIONAL_WITH_CONTRACT",
            message: "Un contrat couvre maintenant ce mois.",
          }),
        ],
        blocking_count: 1,
      }),
    );
    await user.click(
      await screen.findByRole("button", {
        name: "Retirer le versement exceptionnel de Ngoy Henri",
      }),
    );
    await waitFor(() =>
      expect(envois()[0]?.corps).toEqual({
        version: 4,
        withdrawn_inclusions: ["e-2"],
      }),
    );
  });

  it("ne se propose pas à qui ne voit pas les salaires", async () => {
    const { user } = ouvrir(
      modifiable({
        findings: [constat({})],
        blocking_count: 1,
        amounts_visible: false,
      }),
      {},
      ["payroll.read", "payroll.create"],
    );
    // Écarter reste possible : cela ne montre aucun montant.
    await screen.findByRole("button", { name: "Écarter Ngoy Henri de ce cycle" });
    expect(
      screen.queryByRole("button", { name: /somme exceptionnelle/ }),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Autres actions sur ce cycle" }),
    );
    expect(
      (await screen.findAllByRole("menuitem")).map((m) => m.textContent),
    ).toEqual(["Écarter des employés…"]);
  });
});

describe("clôture", () => {
  const versee = (partiel: Partial<CycleDetail> = {}) =>
    cycle({
      status: "paid",
      paid_at: "2026-12-28T09:00:00Z",
      paid_by: { user_id: "u-7", label: "Paul Mutombo" },
      ...partiel,
    });

  it("dit ce qui ne sera plus possible, puis clôture", async () => {
    const { user, envois } = ouvrir(
      versee({ actions: { ...cycle().actions, close: OUI, correct: OUI } }),
      { "POST /payroll/runs/c-1/close": { corps: versee({ status: "closed" }) } },
    );
    await choisirAction(user, "Clôturer cette paie…");
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Clôturer cette paie",
    });
    expect(dialogue).toHaveTextContent(
      "Plus aucun versement ni virement revenu ne pourra y être noté, et rien ne la rouvre. Une erreur se règle par un cycle correctif.",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Clôturer la paie" }),
    );
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(envois().map(({ chemin, corps }) => [chemin, corps])).toEqual([
      ["/payroll/runs/c-1/close", { version: 4 }],
    ]);
  });

  it("garde le dialogue ouvert et dit pourquoi quand un salaire est revenu entre-temps", async () => {
    const { user } = ouvrir(
      versee({ actions: { ...cycle().actions, close: OUI } }),
      {
        "POST /payroll/runs/c-1/close": refus(
          "PAYROLL_HAS_UNPAID",
          "Des salaires restent dus : versez-les avant de clôturer cette paie.",
        ),
      },
    );
    await choisirAction(user, "Clôturer cette paie…");
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Clôturer la paie" }),
    );
    expect(
      await within(dialogue).findByText(/Des salaires restent dus/),
    ).toBeInTheDocument();
  });

  it("montre une paie clôturée comme versée, par qui et quand, avec le correctif possible", async () => {
    const { user } = ouvrir(
      versee({
        status: "closed",
        closed_at: "2026-12-30T09:00:00Z",
        closed_by: { user_id: "u-8", label: "Aline Mbuyi" },
        actions: { ...cycle().actions, close: NON, correct: OUI },
      }),
    );
    expect((await screen.findAllByText("Clôturé")).length).toBeGreaterThan(0);
    expect(screen.getByText(/Aline Mbuyi/)).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Net versé" }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Autres actions sur ce cycle" }),
    );
    expect(
      (await screen.findAllByRole("menuitem")).map((m) => m.textContent),
    ).toEqual(["Imprimer toutes les fiches", "Ouvrir un cycle correctif…"]);
  });
});

describe("toutes les fiches en un document", () => {
  it("s'ouvrent dans la visionneuse, prêtes à imprimer", async () => {
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: () => "blob:fiches",
        revokeObjectURL: () => undefined,
      }),
    );
    const { user, appels } = ouvrir(
      cycle({ status: "paid", paid_at: "2026-12-28T09:00:00Z" }),
      {
        "GET /payroll/runs/c-1/payslips/pdf": () =>
          new Response("%PDF-1.7", {
            status: 200,
            headers: { "Content-Type": "application/pdf" },
          }),
      },
    );
    await choisirAction(user, "Imprimer toutes les fiches");
    const feuille = await screen.findByRole("dialog", {
      name: "Fiches de paie, décembre 2026",
    });
    expect(
      await within(feuille).findByTitle(
        "Toutes les fiches de paie, décembre 2026",
      ),
    ).toHaveAttribute("src", "blob:fiches");
    expect(
      within(feuille).getByRole("button", { name: "Imprimer" }),
    ).toBeEnabled();
    expect(
      appels.mock.calls.filter(([a]) => a.chemin.endsWith("/payslips/pdf")),
    ).toHaveLength(1);
  });

  it("ne se propose ni avant le versement, ni sans voir les salaires", async () => {
    const { user } = ouvrir(
      cycle({
        status: "paid",
        paid_at: "2026-12-28T09:00:00Z",
        amounts_visible: false,
        actions: { ...cycle().actions, close: OUI },
      }),
      {},
      ["payroll.read"],
    );
    await user.click(
      await screen.findByRole("button", { name: "Autres actions sur ce cycle" }),
    );
    expect(
      (await screen.findAllByRole("menuitem")).map((m) => m.textContent),
    ).toEqual(["Clôturer cette paie…"]);
  });
});
