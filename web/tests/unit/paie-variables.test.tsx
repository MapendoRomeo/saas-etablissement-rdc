/** Absences et heures du mois : saisie, reprise par la paie, affichage. */

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { texteQuantite } from "@/features/paie/affichage";
import { EcranRubriquesAvances } from "@/features/paie/configuration";
import { EcranCycle } from "@/features/paie/cycle";
import { EcranCycles } from "@/features/paie/cycles";
import { lireJours, phraseReprise } from "@/features/paie/reprise";
import { DetailRubriques, colonnesDuLivre } from "@/features/paie/tableau-paie";
import type {
  ActionCycle,
  CycleDetail,
  LigneRubrique,
  Rubrique,
  Variable,
} from "@/features/paie/types";
import {
  rendreEcran,
  simulerApi,
  type AppelRecu,
  type ReponsesApi,
} from "../aide/ecran";

const PREPARE = {
  permissions: [
    "payroll.read",
    "payroll.create",
    "salary.read",
    "salary.manage",
  ],
};

const KABILA = {
  id: "e-1",
  display_name: "Kabila Aline",
  employee_number: "EMP-00001",
};

const ABSENCE: Variable = {
  id: "v-1",
  employee: KABILA,
  month: "2026-12",
  kind: "absence",
  component: null,
  quantity: "1.5",
  reason: "Convocation",
  locked: false,
  version: 3,
};

const HEURES: Variable = {
  ...ABSENCE,
  id: "v-2",
  kind: "quantity",
  component: { id: "r-9", name: "Heures supplémentaires", unit_label: "heure" },
  quantity: "6",
  reason: null,
  version: 1,
};

const HEURE_SUP: Rubrique = {
  id: "r-9",
  code: "HSUP",
  name: "Heures supplémentaires",
  kind: "earning",
  calculation_type: "per_unit",
  base: "base_salary",
  default_percentage: null,
  default_amount_minor: 500,
  currency: "USD",
  unit_label: "heure",
  mandatory: false,
  sequence: 1,
  active: true,
  contract_count: 0,
  used: false,
  version: 1,
};

const NON: ActionCycle = { visible: false, allowed: false, reason: null };
const OUI: ActionCycle = { visible: true, allowed: true, reason: null };

function brouillon(partiel: Partial<CycleDetail> = {}): CycleDetail {
  return {
    id: "c-1",
    period_label: "Décembre 2026",
    period_start: "2026-12-01",
    period_end: "2026-12-31",
    payment_date: null,
    working_days: null,
    status: "draft",
    base_currency: "USD",
    exchange_rate: null,
    employee_count: 0,
    excluded_count: 0,
    totals: [],
    total_gross_base_minor: 0,
    total_net_base_minor: 0,
    blocking_count: 0,
    warning_count: 0,
    unpaid: [],
    corrects_run_id: null,
    reverses_run_id: null,
    correction_reason: null,
    cancel_reason: null,
    approval_exception_reason: null,
    created_by: { user_id: "u-9", label: "Grâce Kalala" },
    approved_by: null,
    paid_by: null,
    cancelled_by: null,
    created_at: "2026-12-20T08:00:00Z",
    calculated_at: null,
    approved_at: null,
    paid_at: null,
    cancelled_at: null,
    amounts_visible: true,
    totals_visible: true,
    version: 4,
    findings: [],
    breakdown: [],
    exclusions: [],
    corrections: [],
    payment: null,
    reversal: null,
    reverses: null,
    recovery: [],
    actions: {
      calculate: OUI,
      approve: NON,
      pay: NON,
      pay_payslip: NON,
      fail_payslip: NON,
      cancel: NON,
      correct: NON,
    },
    ...partiel,
  };
}

const page = (items: unknown[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

const envois = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel: AppelRecu) => appel.methode === methode);

function ouvrirOnglet(reponses: ReponsesApi, url = "&mois=2026-12") {
  const appels = simulerApi({
    "GET /payroll/variables": {
      corps: { items: [ABSENCE, HEURES], run: null },
    },
    ...reponses,
  });
  rendreEcran(<EcranRubriquesAvances />, {
    url: `/personnel/paie/rubriques?onglet=variables${url}`,
    session: PREPARE,
  });
  return appels;
}

afterEach(() => vi.unstubAllGlobals());

describe("textes", () => {
  it("accorde l'unité à la quantité", () => {
    expect(texteQuantite("2", "jour")).toBe("2 jours");
    expect(texteQuantite("0.5", "jour")).toBe("0,5 jour");
    expect(texteQuantite("1.5", "heure")).toBe("1,5 heure");
    expect(texteQuantite("6", "heure de nuit")).toBe("6 heures de nuit");
    expect(texteQuantite("3", "fois")).toBe("3 fois");
  });

  it("dit ce que la paie reprendra", () => {
    const vacation = {
      ...HEURES,
      component: { id: "r-8", name: "Vacation", unit_label: "vacation" },
    };
    expect(phraseReprise([])).toBeNull();
    expect(phraseReprise([ABSENCE])).toBe("1 absence sera reprise");
    expect(phraseReprise([ABSENCE, ABSENCE])).toBe("2 absences seront reprises");
    expect(phraseReprise([HEURES])).toBe("1 lot d'heures sera repris");
    expect(
      phraseReprise([ABSENCE, ABSENCE, ABSENCE, HEURES, HEURES]),
    ).toBe("3 absences et 2 lots d'heures seront repris");
    expect(phraseReprise([vacation, HEURES])).toBe(
      "2 éléments à l'unité seront repris",
    );
  });

  it("n'accepte que de vrais jours de travail", () => {
    expect(lireJours("26")).toBe("26");
    expect(lireJours("25,5")).toBe("25.5");
    for (const saisie of ["", "0", "32", "vingt"]) {
      expect(lireJours(saisie), saisie).toBeNull();
    }
  });
});

describe("absences et heures d'un mois", () => {
  it("liste le mois demandé, quantités lisibles et motifs", async () => {
    const appels = ouvrirOnglet({});
    const tableau = await screen.findByRole("table", {
      name: "Absences et heures du mois",
    });
    const [absence, heures] = within(tableau).getAllByRole("row").slice(1);
    expect(absence).toHaveTextContent("Absence non payée");
    expect(absence).toHaveTextContent("1,5 jour");
    expect(absence).toHaveTextContent("Convocation");
    expect(heures).toHaveTextContent("Heures supplémentaires");
    expect(heures).toHaveTextContent("6 heures");
    expect(appels.mock.calls[0]![0].recherche.get("month")).toBe("2026-12");
    expect(screen.getByLabelText("Mois")).toHaveTextContent("Décembre 2026");
  });

  it("enregistre une demi-journée d'absence, même après une coupure", async () => {
    const user = userEvent.setup();
    let coupure = true;
    const appels = ouvrirOnglet({
      "GET /payroll/variables": { corps: { items: [], run: null } },
      "GET /payroll/components": { corps: { items: [HEURE_SUP] } },
      "GET /payroll/employees": page([{ ...KABILA, contract: null }]),
      "POST /payroll/variables": () => {
        if (!coupure) return { statut: 201, corps: ABSENCE };
        coupure = false;
        return { statut: 502 };
      },
    });
    await screen.findByText("Rien n'est saisi pour ce mois.");
    await user.click(
      screen.getAllByRole("button", {
        name: "Ajouter une absence ou des heures",
      })[0]!,
    );
    const feuille = await screen.findByRole("dialog");
    const enregistrer = within(feuille).getByRole("button", {
      name: "Enregistrer l'absence",
    });
    await user.click(enregistrer);
    expect(
      (await within(feuille).findAllByText("Indiquez un nombre supérieur à zéro."))
        .length,
    ).toBeGreaterThan(0);
    await user.click(within(feuille).getByLabelText("Employé"));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    // Qui est parti dans le mois se choisit encore : la liste est celle du mois.
    expect(
      appels.mock.calls
        .map(([appel]) => appel)
        .find(({ chemin }) => chemin === "/payroll/employees")!
        .recherche.get("month"),
    ).toBe("2026-12");
    await user.type(within(feuille).getByLabelText("Jours non payés"), "0,5");
    await user.click(enregistrer);
    // La réponse s'est perdue : le renvoi porte la même clé, rien ne se double.
    await waitFor(() => expect(envois(appels, "POST")).toHaveLength(1));
    await waitFor(() => expect(enregistrer).toBeEnabled());
    expect(feuille).toBeInTheDocument();
    await user.click(enregistrer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const [premier, renvoi] = envois(appels, "POST");
    expect(renvoi!.corps).toEqual({
      kind: "absence",
      employee_id: "e-1",
      component_id: null,
      quantity: "0.5",
      reason: null,
      month: "2026-12",
    });
    const cle = premier!.entetes.get("Idempotency-Key");
    expect(cle).toBeTruthy();
    expect(renvoi!.entetes.get("Idempotency-Key")).toBe(cle);
  });

  it("demande la rubrique des heures et annonce son unité", async () => {
    const user = userEvent.setup();
    const fixe: Rubrique = {
      ...HEURE_SUP,
      id: "r-1",
      name: "Transport",
      calculation_type: "fixed",
      unit_label: null,
    };
    const appels = ouvrirOnglet({
      "GET /payroll/components": { corps: { items: [fixe, HEURE_SUP] } },
      "GET /payroll/employees": page([{ ...KABILA, contract: null }]),
      "POST /payroll/variables": { statut: 201, corps: HEURES },
    });
    await screen.findByRole("table");
    await user.click(
      screen.getByRole("button", { name: "Ajouter une absence ou des heures" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.click(within(feuille).getByText("Heures ou unités"));
    await user.click(within(feuille).getByLabelText("Employé"));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    await user.type(within(feuille).getByLabelText("Quantité"), "6");
    const enregistrer = within(feuille).getByRole("button", {
      name: "Enregistrer la quantité",
    });
    await user.click(enregistrer);
    expect(
      (await within(feuille).findAllByText("Choisissez ce qui est compté."))
        .length,
    ).toBeGreaterThan(0);
    await user.click(within(feuille).getByLabelText("Rubrique"));
    expect(
      screen.queryByRole("option", { name: "Transport" }),
    ).not.toBeInTheDocument();
    await user.click(
      await screen.findByRole("option", { name: "Heures supplémentaires" }),
    );
    expect(within(feuille).getByLabelText("Quantité (heure)")).toHaveValue("6");
    await user.click(enregistrer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "POST")[0]!.corps).toMatchObject({
      kind: "quantity",
      component_id: "r-9",
      quantity: "6",
    });
  });

  it("rattrape une version périmée sans perdre le fil", async () => {
    const user = userEvent.setup();
    let version = 3;
    const appels = ouvrirOnglet({
      "GET /payroll/variables": () => ({
        corps: { items: [{ ...ABSENCE, version }], run: null },
      }),
      "PUT /payroll/variables/v-1": ({ corps }) => {
        if ((corps as { version: number }).version === 4) {
          return { corps: { ...ABSENCE, version: 5 } };
        }
        version = 4;
        return {
          statut: 409,
          corps: {
            code: "VERSION_CONFLICT",
            message: "Cet élément a été modifié entre-temps.",
            details: [],
          },
        };
      },
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Actions sur Absence non payée de Kabila Aline",
      }))[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Modifier…" }));
    const feuille = await screen.findByRole("dialog", {
      name: "Absence non payée",
    });
    const jours = within(feuille).getByLabelText("Jours non payés");
    expect(jours).toHaveValue("1,5");
    await user.clear(jours);
    await user.type(jours, "2");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer" }),
    );
    await user.click(
      await within(feuille).findByRole("button", {
        name: "Charger la version actuelle",
      }),
    );
    await waitFor(() =>
      expect(within(feuille).getByLabelText("Jours non payés")).toHaveValue(
        "1,5",
      ),
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "PUT").map(({ corps }) => corps)).toEqual([
      { quantity: "2", reason: "Convocation", version: 3 },
      { quantity: "1.5", reason: "Convocation", version: 4 },
    ]);
  });

  it("retire une ligne avec sa version, après confirmation", async () => {
    const user = userEvent.setup();
    const appels = ouvrirOnglet({
      "DELETE /payroll/variables/v-1": { statut: 204 },
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Actions sur Absence non payée de Kabila Aline",
      }))[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Retirer…" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("Kabila Aline : Absence non payée, 1,5 jour");
    await user.click(
      within(dialogue).getByRole("button", { name: "Retirer la ligne" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "DELETE")[0]!.recherche.get("version")).toBe("3");
  });

  it("fige ce qu'une paie approuvée a repris et n'y ajoute plus rien", async () => {
    ouvrirOnglet({
      "GET /payroll/variables": {
        corps: {
          items: [{ ...ABSENCE, locked: true }],
          run: { id: "c-1", status: "approved" },
        },
      },
    });
    expect(
      await screen.findByText("La paie de ce mois est approuvée"),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ouvrir le cycle" })).toHaveAttribute(
      "href",
      "/personnel/paie/c-1",
    );
    expect(screen.getAllByText("Reprise en paie").length).toBeGreaterThan(0);
    expect(
      screen.queryByRole("button", { name: /^Actions sur Absence/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Ajouter une absence/ }),
    ).not.toBeInTheDocument();
  });

  it("rappelle de recalculer un cycle déjà calculé", async () => {
    ouvrirOnglet({
      "GET /payroll/variables": {
        corps: { items: [ABSENCE], run: { id: "c-1", status: "calculated" } },
      },
    });
    expect(await screen.findByText(/recalculez le cycle/)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Ajouter une absence/ }),
    ).toBeInTheDocument();
  });

  it("prévient qu'un mois versé se règle par un correctif", async () => {
    ouvrirOnglet({
      "GET /payroll/variables": {
        corps: { items: [ABSENCE], run: { id: "c-1", status: "paid" } },
      },
    });
    expect(
      await screen.findByText(/sera réglé par un cycle correctif/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Ajouter une absence/ }),
    ).toBeInTheDocument();
  });

  it("n'ouvre pas l'onglet à qui ne prépare pas la paie", async () => {
    simulerApi({
      "GET /payroll/components": { corps: { items: [], amounts_visible: true } },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques",
      session: { permissions: ["payroll.read", "payroll.approve"] },
    });
    await screen.findByRole("tab", { name: "Avances" });
    expect(
      screen.queryByRole("tab", { name: "Absences et heures" }),
    ).not.toBeInTheDocument();
  });
});

describe("préparation du cycle", () => {
  it("rappelle les absences du mois choisi et demande les jours de travail", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/runs": page([]),
      "GET /payroll/variables": {
        corps: { items: [ABSENCE, HEURES], run: null },
      },
      "POST /payroll/runs": { statut: 201, corps: brouillon() },
    });
    rendreEcran(<EcranCycles />, {
      url: "/personnel/paie",
      session: PREPARE,
    });
    await screen.findByText("Aucun cycle de paie n'est encore préparé.");
    await user.click(
      screen.getAllByRole("button", { name: "Préparer un cycle" })[0]!,
    );
    const feuille = await screen.findByRole("dialog");
    expect(
      await within(feuille).findByText(
        "1 absence et 1 lot d'heures seront repris.",
      ),
    ).toBeInTheDocument();
    const preparer = within(feuille).getByRole("button", {
      name: "Préparer le cycle",
    });
    await user.click(preparer);
    expect(
      (
        await within(feuille).findAllByText(
          "Indiquez un nombre de jours, de 1 à 31.",
        )
      ).length,
    ).toBeGreaterThan(0);
    expect(envois(appels, "POST")).toHaveLength(0);
    await user.type(
      within(feuille).getByLabelText("Jours de travail du mois"),
      "26",
    );
    await user.click(preparer);
    await waitFor(() => expect(envois(appels, "POST")).toHaveLength(1));
    expect(envois(appels, "POST")[0]!.corps).toMatchObject({
      working_days: "26",
    });
  });

  it("demande les jours de travail qui manquent, puis recalcule", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/runs/c-1": {
        corps: brouillon({
          status: "calculated",
          blocking_count: 1,
          findings: [
            {
              code: "WORKING_DAYS_REQUIRED",
              severity: "blocking",
              employee: KABILA,
              message: "Absence non payée en décembre 2026.",
              amounts: null,
            },
          ],
        }),
      },
      "GET /payroll/variables": { corps: { items: [ABSENCE], run: null } },
      "POST /payroll/runs/c-1/calculate": { corps: brouillon() },
    });
    rendreEcran(<EcranCycle id="c-1" />, {
      url: "/personnel/paie/c-1",
      session: PREPARE,
    });
    expect(
      await screen.findByText("1 absence sera reprise au calcul."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Voir la liste" }),
    ).toHaveAttribute(
      "href",
      "/personnel/paie/rubriques?onglet=variables&mois=2026-12",
    );
    const anomalies = screen.getByRole("region", {
      name: "À corriger avant l'approbation (1)",
    });
    await user.click(
      within(anomalies).getByRole("button", {
        name: "Indiquer les jours de travail",
      }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Jours de travail du mois",
    });
    await user.type(
      within(dialogue).getByLabelText("Jours de travail du mois"),
      "25,5",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer et calculer" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "POST")[0]!.corps).toEqual({
      version: 4,
      working_days: "25.5",
    });
  });

  it("ne compte pas les absences d'un employé écarté", async () => {
    simulerApi({
      "GET /payroll/runs/c-1": {
        corps: brouillon({
          exclusions: [
            {
              employee: KABILA,
              reason: "Bénévole",
              excluded_by: { user_id: "u-9", label: "Grâce Kalala" },
            },
          ],
        }),
      },
      "GET /payroll/variables": { corps: { items: [ABSENCE], run: null } },
    });
    rendreEcran(<EcranCycle id="c-1" />, {
      url: "/personnel/paie/c-1",
      session: PREPARE,
    });
    expect(
      await screen.findByText("Aucune absence ni heure n'est saisie pour ce mois."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /jours de travail/ }),
    ).not.toBeInTheDocument();
  });
});

describe("paie calculée", () => {
  const absence: LigneRubrique = {
    kind: "absence",
    label: "Absences non payées",
    percentage: null,
    quantity: "2",
    base_amount_minor: 40_000,
    amount_minor: 3_077,
    note: "Sur 26 jours de travail, salaire mensuel 400,00 USD",
  };
  const heures: LigneRubrique = {
    kind: "earning",
    label: "Heures supplémentaires",
    percentage: null,
    quantity: "6",
    base_amount_minor: 500,
    amount_minor: 3_000,
    note: "Examens",
  };

  it("écrit les jours et les heures dans le détail d'un salarié", () => {
    render(<DetailRubriques lignes={[absence, heures]} devise="USD" />);
    const [jours, sup] = screen.getAllByRole("listitem");
    expect(jours).toHaveTextContent("Absences non payées2 jours");
    expect(jours).toHaveTextContent("−30,77");
    expect(sup).toHaveTextContent("Heures supplémentaires6 × 5,00");
    expect(sup).toHaveTextContent("30,00");
  });

  it("place les absences avant le brut qu'elles diminuent", () => {
    const poste = (kind: LigneRubrique["kind"], label: string) => ({
      kind,
      label,
      currency: "USD" as const,
      employee_count: 1,
      amount_minor: 1,
    });
    const colonnes = colonnesDuLivre(
      {
        breakdown: [
          poste("base", "Salaire de base"),
          poste("absence", "Absences non payées"),
          poste("deduction", "Retenue"),
        ],
      },
      {
        currency: "USD",
        employee_count: 1,
        gross_minor: 36_923,
        deductions_minor: 0,
        advances_minor: 0,
        employer_minor: 0,
        already_settled_minor: 0,
        overpaid_minor: 0,
        net_minor: 36_923,
        base_net_minor: 36_923,
      },
    );
    expect(colonnes.map(({ titre }) => titre)).toEqual([
      "Salaire de base",
      "Absences non payées",
      "Brut",
      "Retenue",
      "Net à payer",
    ]);
    expect(colonnes[1]!.deduction).toBe(true);
  });
});
