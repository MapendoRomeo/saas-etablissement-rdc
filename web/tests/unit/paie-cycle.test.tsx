/** Cycles de paie : préparation, vérification, approbation et versement. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranCycle } from "@/features/paie/cycle";
import { EcranCycles, bornesDuMois, moisProposes } from "@/features/paie/cycles";
import type {
  ActionCycle,
  Constat,
  Avance,
  CycleDetail,
  LignePaie,
  PageDeCycles,
} from "@/features/paie/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const NON: ActionCycle = { visible: false, allowed: false, reason: null };
const OUI: ActionCycle = { visible: true, allowed: true, reason: null };

const KABILA = {
  id: "e-1",
  display_name: "Kabila Aline",
  employee_number: "EMP-00001",
  function_title: "Enseignante",
};
const NGOY = {
  id: "e-2",
  display_name: "Ngoy Henri",
  employee_number: "EMP-00002",
};

function cycle(partiel: Partial<CycleDetail> = {}): CycleDetail {
  return {
    id: "c-1",
    period_label: "Décembre 2026",
    period_start: "2026-12-01",
    period_end: "2026-12-31",
    payment_date: null,
    working_days: null,
    status: "calculated",
    base_currency: "USD",
    exchange_rate: null,
    employee_count: 1,
    excluded_count: 0,
    totals: [
      {
        currency: "USD",
        employee_count: 1,
        gross_minor: 44_000,
        deductions_minor: 2_200,
        advances_minor: 10_000,
        employer_minor: 0,
        already_settled_minor: 0,
        overpaid_minor: 0,
        net_minor: 31_800,
        base_net_minor: 31_800,
      },
    ],
    total_gross_base_minor: 44_000,
    total_net_base_minor: 31_800,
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
    calculated_at: "2026-12-20T08:05:00Z",
    approved_at: null,
    paid_at: null,
    cancelled_at: null,
    amounts_visible: true,
    totals_visible: true,
    version: 4,
    findings: [],
    breakdown: [
      { kind: "base", label: "Salaire de base", currency: "USD", employee_count: 1, amount_minor: 40_000 },
      { kind: "earning", label: "Prime", currency: "USD", employee_count: 1, amount_minor: 4_000 },
      { kind: "deduction", label: "Retenue d'essai", currency: "USD", employee_count: 1, amount_minor: 2_200 },
      { kind: "advance", label: "Avances", currency: "USD", employee_count: 1, amount_minor: 10_000 },
    ],
    exclusions: [],
    corrections: [],
    payment: null,
    reversal: null,
    reverses: null,
    recovery: [],
    actions: {
      calculate: NON,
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

const LIGNE: LignePaie = {
  id: "l-1",
  employee: KABILA,
  contract_id: "k-1",
  currency: "USD",
  days_covered: 22,
  days_in_period: 31,
  base_salary_minor: 40_000,
  gross_minor: 44_000,
  deductions_minor: 2_200,
  advances_minor: 10_000,
  employer_minor: 0,
  already_settled_minor: 0,
  overpaid_minor: 0,
  net_minor: 31_800,
  base_net_minor: 31_800,
  lines: [
    { kind: "base", label: "Salaire de base", percentage: null, base_amount_minor: null, amount_minor: 40_000, note: "22 jours sur 31" },
    { kind: "earning", label: "Prime", percentage: "10", base_amount_minor: 40_000, amount_minor: 4_000, note: null },
    { kind: "deduction", label: "Retenue d'essai", percentage: "5", base_amount_minor: 44_000, amount_minor: 2_200, note: null },
    { kind: "advance", label: "Avance du 02/12/2026", percentage: null, base_amount_minor: null, amount_minor: 10_000, note: "Soins" },
  ],
  payslip: null,
};

const page = (items: unknown[], restent: PageDeCycles["unpaid_runs"] = []) => ({
  corps: {
    items,
    page: 1,
    page_size: 100,
    total: items.length,
    unpaid_runs: restent,
  },
});

function ouvrir(detail: CycleDetail, reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    "GET /payroll/runs/c-1": { corps: detail },
    "GET /payroll/runs/c-1/items": page([LIGNE]),
    "GET /payroll/variables": { corps: { items: [], run: null } },
    ...reponses,
  });
  rendreEcran(<EcranCycle id="c-1" />, {
    url: "/personnel/paie/c-1",
    session: { permissions: ["payroll.read", "salary.read"] },
  });
  return appels;
}

const refus = (
  code: string,
  message: string,
  statut = 409,
  details: string[] = [],
) => ({
  statut,
  corps: { code, message, details, request_id: "req_1" },
});

afterEach(() => vi.unstubAllGlobals());

describe("mois d'un cycle", () => {
  it("couvre un mois civil entier, février bissextile compris", () => {
    expect(bornesDuMois("2028-02")).toEqual({
      period_start: "2028-02-01",
      period_end: "2028-02-29",
    });
    expect(bornesDuMois("2026-12").period_end).toBe("2026-12-31");
  });

  it("propose le mois suivant, le mois courant et les précédents", () => {
    const mois = moisProposes("2026-12-24");
    expect(mois[0]).toEqual({ valeur: "2027-01", libelle: "Janvier 2027" });
    expect(mois[1]).toEqual({ valeur: "2026-12", libelle: "Décembre 2026" });
    expect(mois).toHaveLength(13);
  });
});

describe("liste des cycles", () => {
  it("prépare le cycle d'un mois et explique les trois personnes", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/runs": page([]),
      "GET /payroll/variables": { corps: { items: [], run: null } },
      "POST /payroll/runs": { statut: 201, corps: cycle() },
    });
    rendreEcran(<EcranCycles />, {
      url: "/personnel/paie",
      session: { permissions: ["payroll.read", "payroll.create"] },
    });
    await screen.findByText("Aucun cycle de paie n'est encore préparé.");
    await user.click(
      screen.getAllByRole("button", { name: "Préparer un cycle" })[0]!,
    );
    const feuille = await screen.findByRole("dialog");
    expect(
      within(feuille).getByText(/Trois personnes différentes interviennent/),
    ).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Préparer le cycle" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.some(([appel]) => appel.methode === "POST"),
      ).toBe(true),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    const corps = envoi.corps as Record<string, string>;
    expect(corps.period_start).toMatch(/^\d{4}-\d{2}-01$/);
    expect(corps.period_end!.slice(0, 7)).toBe(corps.period_start!.slice(0, 7));
  });

  it("n'offre pas la préparation sans la permission", async () => {
    simulerApi({ "GET /payroll/runs": page([cycle()]) });
    rendreEcran(<EcranCycles />, {
      url: "/personnel/paie",
      session: { permissions: ["payroll.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Cycles de paie" });
    expect(
      within(tableau).getByRole("link", { name: "Décembre 2026" }),
    ).toHaveAttribute("href", "/personnel/paie/c-1");
    expect(within(tableau).getByText("318,00 USD")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Préparer un cycle" }),
    ).not.toBeInTheDocument();
  });
});

describe("vérification d'un cycle", () => {
  it("montre les anomalies avant le tableau et nomme l'employé", async () => {
    const constats: Constat[] = [
      {
        code: "NO_DEDUCTION",
        severity: "warning",
        employee: null,
        message: "Aucune retenue n'est configurée : ni cotisation ni impôt.",
        amounts: null,
      },
      {
        code: "NET_NEGATIVE",
        severity: "blocking",
        employee: NGOY,
        message: "Les retenues dépassent le brut.",
        amounts: {
          currency: "USD",
          gross_minor: 40_000,
          deductions_minor: 50_000,
          missing_minor: 10_000,
        },
      },
    ];
    ouvrir(
      cycle({
        findings: constats,
        blocking_count: 1,
        warning_count: 1,
        actions: { ...cycle().actions, calculate: OUI },
      }),
    );
    const bloquants = await screen.findByRole("region", {
      name: "À corriger avant l'approbation (1)",
    });
    expect(within(bloquants).getByText("Ngoy Henri")).toBeInTheDocument();
    expect(within(bloquants).getByText(/il manque 100,00/)).toBeInTheDocument();
    const livre = await screen.findByRole("table");
    expect(
      bloquants.compareDocumentPosition(livre) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      screen.getByText(/ni cotisation ni impôt/),
    ).toBeInTheDocument();
  });

  it("présente une colonne par rubrique, un total et le détail d'un employé", async () => {
    const user = userEvent.setup();
    ouvrir(cycle());
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    expect(
      within(livre)
        .getAllByRole("columnheader")
        .map((entete) => entete.textContent),
    ).toEqual([
      "Employé",
      "Salaire de base",
      "Prime",
      "Brut",
      "Retenue d'essai",
      "Avances",
      "Net à payer",
    ]);
    const total = within(livre).getByRole("row", { name: /Total général/ });
    expect(total).toHaveTextContent("318,00");
    expect(total).toHaveTextContent("−22,00");

    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    const detail = await screen.findByRole("dialog", { name: "Kabila Aline" });
    expect(
      within(detail).getByText("22 jours sous contrat sur 31."),
    ).toBeInTheDocument();
    expect(within(detail).getByText(/5 % de/)).toHaveTextContent("440,00");
  });

  it("écarte un employé avec un motif puis recalcule", async () => {
    const user = userEvent.setup();
    const sansContrat: Constat = {
      code: "NO_CONTRACT",
      severity: "blocking",
      employee: NGOY,
      message: "Aucun contrat en vigueur en décembre 2026.",
      amounts: null,
    };
    const appels = ouvrir(
      cycle({
        findings: [sansContrat],
        blocking_count: 1,
        actions: { ...cycle().actions, calculate: OUI },
      }),
      { "POST /payroll/runs/c-1/calculate": { corps: cycle() } },
    );
    await user.click(
      await screen.findByRole("button", {
        name: "Écarter Ngoy Henri de ce cycle",
      }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Écarter Ngoy Henri de ce cycle",
    });
    const envoyer = within(dialogue).getByRole("button", {
      name: "Écarter et recalculer",
    });
    await user.click(envoyer);
    expect(
      await within(dialogue).findByText("Un champ est à corriger."),
    ).toBeInTheDocument();
    await user.type(within(dialogue).getByLabelText("Motif"), "Bénévole");
    await user.click(envoyer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      version: 4,
      exclusions: [{ employee_id: "e-2", reason: "Bénévole" }],
    });
  });

  it("explique la séparation des tâches avant le bouton", async () => {
    ouvrir(
      cycle({
        actions: {
          ...cycle().actions,
          approve: {
            visible: true,
            allowed: false,
            reason:
              "Vous avez créé ce cycle : une autre personne doit l'approuver.",
          },
        },
      }),
    );
    const bouton = await screen.findByRole("button", {
      name: "Approuver le cycle",
    });
    expect(bouton).toBeDisabled();
    expect(
      screen.getByText(
        "Vous avez créé ce cycle : une autre personne doit l'approuver.",
      ),
    ).toBeInTheDocument();
  });

  it("masque les montants sans la permission de les lire", async () => {
    const masque = cycle({
      amounts_visible: false,
      totals_visible: false,
      total_net_base_minor: null,
    });
    masque.totals[0] = {
      ...masque.totals[0]!,
      gross_minor: null,
      net_minor: null,
    };
    ouvrir(masque);
    expect(
      await screen.findByText("Les montants sont masqués"),
    ).toBeInTheDocument();
    expect(screen.queryByText("318,00 USD")).not.toBeInTheDocument();
    expect(screen.queryByText(/au taux de/)).not.toBeInTheDocument();
    // Le grand chiffre compte alors des employés, plus un net.
    expect(
      screen.getByRole("heading", { name: /^Employés (à payer|payés)$/ }),
    ).toBeInTheDocument();
  });

  it("montre la masse salariale à qui approuve, sans les salaires", async () => {
    ouvrir(cycle({ amounts_visible: false }));
    expect(
      await screen.findByText("Les salaires de chacun sont masqués"),
    ).toBeInTheDocument();
    expect(screen.getAllByText("318,00 USD").length).toBeGreaterThan(0);
    expect(screen.queryByText("masqué pour votre rôle")).not.toBeInTheDocument();
  });
});

describe("décisions", () => {
  const aApprouver = cycle({
    actions: { ...cycle().actions, approve: OUI },
  });

  it("demande le motif d'une exception quand l'approbateur est payé par le cycle", async () => {
    const user = userEvent.setup();
    let essais = 0;
    const appels = ouvrir(aApprouver, {
      "POST /payroll/runs/c-1/approve": () => {
        essais += 1;
        return essais === 1
          ? refus(
              "PAYROLL_APPROVER_BENEFICIARY",
              "Ce cycle contient votre propre paie.",
              422,
              ["exception_reason : Ce cycle contient votre propre paie."],
            )
          : { corps: cycle({ status: "approved" }) };
      },
    });
    await user.click(
      await screen.findByRole("button", { name: "Approuver le cycle" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Approuver le cycle de paie",
    });
    const approuver = within(dialogue).getByRole("button", {
      name: "Approuver le cycle",
    });
    await user.click(approuver);
    const motif = await within(dialogue).findByLabelText("Motif de l'exception");
    expect(within(dialogue).getAllByText(/votre propre paie/)).toHaveLength(1);
    expect(dialogue).not.toHaveTextContent("exception_reason");
    await user.type(motif, "Seule personne habilitée");
    await user.click(approuver);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envois = appels.mock.calls.filter(([a]) => a.methode === "POST");
    expect(envois.map(([a]) => a.corps)).toEqual([
      { version: 4, exception_reason: null },
      { version: 4, exception_reason: "Seule personne habilitée" },
    ]);
  });

  it("confirme l'identité puis reprend l'approbation", async () => {
    const user = userEvent.setup();
    let confirme = false;
    const appels = ouvrir(aApprouver, {
      "POST /payroll/runs/c-1/approve": () =>
        confirme
          ? { corps: cycle({ status: "approved" }) }
          : refus("STEP_UP_REQUIRED", "Réauthentification requise.", 401),
      "POST /api/auth/step-up": () => {
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    await user.click(
      await screen.findByRole("button", { name: "Approuver le cycle" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Approuver le cycle de paie",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Approuver le cycle" }),
    );
    const mdp = await screen.findByLabelText("Mot de passe");
    await user.type(mdp, "un-mot-de-passe{Enter}");
    await waitFor(() =>
      expect(
        appels.mock.calls.filter(([a]) => a.chemin.endsWith("/approve")),
      ).toHaveLength(2),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("n'approuve rien quand la confirmation d'identité est abandonnée", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(aApprouver, {
      "POST /payroll/runs/c-1/approve": () =>
        refus("STEP_UP_REQUIRED", "Réauthentification requise.", 401),
    });
    await user.click(
      await screen.findByRole("button", { name: "Approuver le cycle" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Approuver le cycle de paie",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Approuver le cycle" }),
    );
    const identite = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.click(within(identite).getByRole("button", { name: "Annuler" }));
    expect(
      await within(dialogue).findByText(
        "Votre identité n'a pas été confirmée : rien n'a été enregistré.",
      ),
    ).toBeInTheDocument();
    expect(
      appels.mock.calls.filter(([a]) => a.chemin.endsWith("/approve")),
    ).toHaveLength(1);
  });

  it("enregistre le versement une seule fois, avec une clé et une référence", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      cycle({
        status: "approved",
        actions: { ...cycle().actions, pay: OUI },
      }),
      {
        "GET /finance/payment-methods": {
          corps: {
            items: [
              { id: "m-1", name: "Virement bancaire", active: true },
              { id: "m-2", name: "Ancien mode", active: false },
            ],
          },
        },
        "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
      },
    );
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer le versement" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Enregistrer le versement des salaires",
    });
    const reference = await within(feuille).findByLabelText("Référence");
    expect(within(feuille).getByText("318,00 USD")).toBeInTheDocument();
    const enregistrer = within(feuille).getByRole("button", {
      name: "Enregistrer le versement",
    });
    await user.click(enregistrer);
    expect(
      await within(feuille).findByText("Un champ est à corriger."),
    ).toBeInTheDocument();
    await user.type(reference, "VIR-2026-0042");
    await user.click(enregistrer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envois = appels.mock.calls.filter(([a]) => a.methode === "POST");
    expect(envois).toHaveLength(1);
    expect(envois[0]![0].entetes.get("Idempotency-Key")).toBeTruthy();
    expect(envois[0]![0].corps).toMatchObject({
      version: 4,
      payment_method_id: "m-1",
      reference: "VIR-2026-0042",
    });
  });

  it("ouvre un correctif motivé depuis un cycle versé", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      cycle({
        status: "paid",
        actions: { ...cycle().actions, correct: OUI },
      }),
      {
        "POST /payroll/runs/c-1/correct": {
          statut: 201,
          corps: cycle({ id: "c-2", status: "draft" }),
        },
      },
    );
    await user.click(
      await screen.findByRole("button", {
        name: "Autres actions sur ce cycle",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Ouvrir un cycle correctif…",
      }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Ouvrir un cycle correctif",
    });
    await user.type(
      within(dialogue).getByLabelText("Raison de la correction"),
      "Prime oubliée",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Ouvrir le correctif" }),
    );
    await waitFor(() => {
      const envoi = appels.mock.calls.find(([a]) => a.methode === "POST");
      expect(envoi?.[0].corps).toEqual({ reason: "Prime oubliée" });
    });
  });
});

/** Kabila n'a pas reçu son virement. */
const FICHE_DUE: LignePaie = {
  ...LIGNE,
  payslip: {
    id: "f-1",
    number: "FDP-2026-00001",
    payment_status: "pending",
    payments: [
      {
        id: "v-1",
        status: "failed",
        payment_date: "2026-12-28",
        method: "Virement bancaire",
        reference: "VIR-2026-0042",
        document_id: null,
        recorded_at: "2026-12-28T09:00:00Z",
        failure_reason: "Compte clôturé",
        failed_at: "2026-12-28T09:00:00Z",
      },
    ],
  },
};

const MODES = {
  "GET /finance/payment-methods": {
    corps: { items: [{ id: "m-1", name: "Virement bancaire", active: true }] },
  },
};

const incomplet = (partiel: Partial<CycleDetail> = {}) =>
  cycle({
    status: "partially_paid",
    employee_count: 2,
    unpaid: [{ currency: "USD", employee_count: 1, net_minor: 31_800 }],
    paid_at: "2026-12-28T09:00:00Z",
    actions: { ...cycle().actions, pay_payslip: OUI, fail_payslip: OUI },
    ...partiel,
  });

describe("versement salarié par salarié", () => {
  it("coche un virement refusé, en demande le motif et l'envoie avec le versement", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      cycle({ status: "approved", actions: { ...cycle().actions, pay: OUI } }),
      { ...MODES, "POST /payroll/runs/c-1/pay": { corps: incomplet() } },
    );
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer le versement" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.type(
      await within(feuille).findByLabelText("Référence"),
      "VIR-2026-0042",
    );
    await user.click(
      within(feuille).getByRole("switch", {
        name: "La banque a refusé des virements",
      }),
    );
    await user.click(
      await within(feuille).findByRole("checkbox", { name: "Kabila Aline" }),
    );
    const enregistrer = within(feuille).getByRole("button", {
      name: "Enregistrer le versement",
    });
    await user.click(enregistrer);
    expect(
      await within(feuille).findByText("Indiquez ce que dit la banque."),
    ).toBeInTheDocument();
    await user.type(
      within(feuille).getByLabelText("Motif du refus, Kabila Aline"),
      "Compte clôturé",
    );
    await user.click(enregistrer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envois = appels.mock.calls.filter(([a]) => a.methode === "POST");
    expect(envois).toHaveLength(1);
    expect(envois[0]![0].corps).toMatchObject({
      reference: "VIR-2026-0042",
      failures: [{ item_id: "l-1", reason: "Compte clôturé" }],
    });
  });

  it("écrit sous l'employé le refus du serveur qui le vise", async () => {
    const user = userEvent.setup();
    ouvrir(
      cycle({ status: "approved", actions: { ...cycle().actions, pay: OUI } }),
      {
        ...MODES,
        // Montants masqués : l'écran ne sait pas que ce net est nul.
        "GET /payroll/runs/c-1/items": page([
          LIGNE,
          { ...LIGNE, id: "l-2", employee: NGOY, net_minor: null },
        ]),
        "POST /payroll/runs/c-1/pay": refus(
          "VALIDATION_ERROR",
          "Certains champs sont invalides.",
          422,
          ["failures.0.item_id : Cette paie n'a rien à verser."],
        ),
      },
    );
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer le versement" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.type(await within(feuille).findByLabelText("Référence"), "VIR-1");
    await user.click(
      within(feuille).getByRole("switch", {
        name: "La banque a refusé des virements",
      }),
    );
    const ngoy = await within(feuille).findByRole("checkbox", {
      name: "Ngoy Henri",
    });
    await user.click(ngoy);
    await user.type(
      within(feuille).getByLabelText("Motif du refus, Ngoy Henri"),
      "Compte clôturé",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le versement" }),
    );
    await waitFor(() =>
      expect(ngoy).toHaveAccessibleDescription(/Cette paie n'a rien à verser/),
    );
    expect(feuille).not.toHaveTextContent("failures");
  });

  it("montre ce qui reste dû, à qui et pourquoi, puis verse cette fiche", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(incomplet(), {
      ...MODES,
      "GET /payroll/runs/c-1/items": page([FICHE_DUE]),
      "POST /payroll/payslips/f-1/payment": {
        statut: 201,
        corps: { ...FICHE_DUE.payslip, payment_status: "paid" },
      },
    });
    const restes = await screen.findByRole("region", {
      name: "Salaires à verser de nouveau",
    });
    expect(
      await within(restes).findByText(/VIR-2026-0042 non abouti.*Compte clôturé/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("img", { name: "1 salaire versé sur 2" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Reste dû : 318,00 USD.")).toBeInTheDocument();
    const demande = appels.mock.calls.find(
      ([a]) => a.recherche.get("payment_status") === "pending",
    );
    expect(demande).toBeDefined();
    await user.click(
      within(restes).getByRole("button", {
        name: "Verser le salaire de Kabila Aline",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Verser le salaire de Kabila Aline",
    });
    await user.type(
      await within(feuille).findByLabelText("Référence"),
      "VIR-2026-0043",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Verser ce salaire" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
    expect(envoi.corps).toMatchObject({
      payment_method_id: "m-1",
      reference: "VIR-2026-0043",
    });
  });

  it("explique pourquoi l'on ne peut pas verser une fiche restée due", async () => {
    const raison = "Vous avez créé ce cycle : une autre personne doit le verser.";
    ouvrir(
      incomplet({
        actions: {
          ...cycle().actions,
          pay_payslip: { visible: true, allowed: false, reason: raison },
        },
      }),
      { "GET /payroll/runs/c-1/items": page([FICHE_DUE]) },
    );
    const bouton = await screen.findByRole("button", {
      name: "Verser le salaire de Kabila Aline",
    });
    expect(bouton).toBeDisabled();
    expect(bouton).toHaveAccessibleDescription(raison);
  });

  it("signale un virement revenu depuis le détail d'un employé", async () => {
    const user = userEvent.setup();
    const versee: LignePaie = {
      ...FICHE_DUE,
      payslip: {
        ...FICHE_DUE.payslip!,
        payment_status: "paid",
        payments: [
          {
            ...FICHE_DUE.payslip!.payments[0]!,
            status: "paid",
            failure_reason: null,
            failed_at: null,
          },
        ],
      },
    };
    const appels = ouvrir(
      cycle({
        status: "paid",
        actions: { ...cycle().actions, fail_payslip: OUI },
      }),
      {
        "GET /payroll/runs/c-1/items": page([versee]),
        "POST /payroll/payslips/f-1/payment/fail": { corps: FICHE_DUE.payslip },
      },
    );
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    const detail = await screen.findByRole("dialog", { name: "Kabila Aline" });
    expect(
      within(detail).getByText(/Versé le 28\/12\/2026, Virement bancaire/),
    ).toBeInTheDocument();
    await user.click(
      within(detail).getByRole("button", { name: "Signaler un virement revenu" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Signaler un virement revenu",
    });
    await user.type(
      within(dialogue).getByLabelText("Ce que dit la banque"),
      "Compte clôturé",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Signaler le retour" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toEqual({ reason: "Compte clôturé" }),
    );
  });

  it("rappelle sur l'accueil de la paie les salaires restés dus", async () => {
    simulerApi({
      "GET /payroll/runs": page(
        [incomplet()],
        [{ id: "c-1", period_label: "Décembre 2026", employee_count: 2 }],
      ),
    });
    rendreEcran(<EcranCycles />, {
      url: "/personnel/paie",
      session: { permissions: ["payroll.read"] },
    });
    const titre = await screen.findByText("2 salaires à verser de nouveau");
    const alerte = titre.closest('[data-slot="alerte"]') as HTMLElement;
    expect(
      within(alerte).getByRole("link", { name: "Décembre 2026" }),
    ).toHaveAttribute("href", "/personnel/paie/c-1");
    expect(screen.getAllByText("Versement incomplet").length).toBeGreaterThan(0);
  });
});

describe("cycle inverse", () => {
  const demande = {
    id: "c-9",
    period_label: "Décembre 2026, annulation",
    status: "calculated" as const,
    reason: "Primes erronées",
    created_by: { user_id: "u-9", label: "Grâce Kalala" },
    created_at: "2026-12-29T08:00:00Z",
  };
  const inverse = (partiel: Partial<CycleDetail> = {}) =>
    cycle({
      period_label: "Décembre 2026, annulation",
      reverses_run_id: "c-0",
      correction_reason: "Primes erronées",
      reverses: { ...demande, id: "c-0", period_label: "Décembre 2026", status: "paid" },
      total_net_base_minor: -31_800,
      totals: [{ ...cycle().totals[0]!, net_minor: -31_800, gross_minor: -44_000 }],
      ...partiel,
    });

  it("demande l'annulation d'une paie versée et ouvre le cycle inverse", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      cycle({ status: "paid", actions: { ...cycle().actions, cancel: OUI } }),
      { "POST /payroll/runs/c-1/cancel": { statut: 201, corps: inverse({ id: "c-9" }) } },
    );
    await user.click(
      await screen.findByRole("button", { name: "Autres actions sur ce cycle" }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Demander l'annulation…" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Demander l'annulation de cette paie",
    });
    expect(dialogue).toHaveTextContent("Rien ne change avant");
    await user.type(within(dialogue).getByLabelText("Motif"), "Primes erronées");
    await user.click(
      within(dialogue).getByRole("button", { name: "Demander l'annulation" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toEqual({ reason: "Primes erronées", version: 4 }),
    );
  });

  it("dit ce qu'il annule et ce que l'approbation fera récupérer", async () => {
    ouvrir(
      inverse({
        recovery: [
          {
            currency: "USD",
            employee_count: 2,
            amount_minor: 95_000,
            recovered_minor: 0,
            repaid_minor: 0,
            remaining_minor: 95_000,
          },
        ],
        actions: { ...cycle().actions, approve: OUI },
      }),
    );
    expect(
      await screen.findByRole("heading", {
        name: "Annule la paie de décembre 2026",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Voir la paie d'origine" }),
    ).toHaveAttribute("href", "/personnel/paie/c-0");
    expect(screen.getByText(/il faudra récupérer/)).toHaveTextContent(
      "950,00 USD (2 employés)",
    );
    expect(screen.getAllByText("−318,00 USD").length).toBeGreaterThan(0);
    expect(
      screen.getByRole("button", { name: "Approuver l'annulation" }),
    ).toBeEnabled();
  });

  it("prévient sur la paie d'origine qu'une annulation attend une décision", async () => {
    ouvrir(cycle({ status: "approved", reversal: demande }));
    const titre = await screen.findByText("L'annulation de ce cycle est demandée");
    const alerte = titre.closest('[data-slot="alerte"]') as HTMLElement;
    expect(alerte).toHaveTextContent("Grâce Kalala : Primes erronées");
    expect(
      within(alerte).getByRole("link", { name: "Voir la demande" }),
    ).toHaveAttribute("href", "/personnel/paie/c-9");
  });

  it("ne dit plus « à verser » d'une paie annulée", async () => {
    ouvrir(
      cycle({
        status: "cancelled",
        cancel_reason: "Primes erronées",
        reversal: { ...demande, status: "applied" },
      }),
    );
    const resume = await screen.findByRole("region", {
      name: "Résumé du cycle",
    });
    expect(resume).not.toHaveTextContent("à verser");
    expect(
      within(resume).getByRole("heading", { name: "Net du cycle" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Voir l'annulation" }),
    ).toHaveAttribute("href", "/personnel/paie/c-9");
  });

  it("montre le total à récupérer et note un remboursement avec sa référence", async () => {
    const user = userEvent.setup();
    const dette: Avance = {
      id: "a-1",
      employee: KABILA,
      amount_minor: 35_000,
      remaining_minor: 25_000,
      reserved_minor: 0,
      installment_minor: null,
      currency: "USD",
      request_date: "2026-12-29",
      reason: "Paie annulée : décembre 2026",
      status: "approved",
      requested_by: demande.created_by,
      approved_by: null,
      approved_at: null,
      cancel_reason: null,
      origin_run_id: "c-1",
      repayments: [
        { amount_minor: 10_000, reference: "REC-1", repaid_on: "2026-12-30" },
      ],
      can_repay: true,
      can_approve: false,
      can_cancel: false,
    };
    const appels = ouvrir(
      inverse({
        status: "applied",
        recovery: [
          {
            currency: "USD",
            employee_count: 1,
            amount_minor: 35_000,
            recovered_minor: 10_000,
            repaid_minor: 10_000,
            remaining_minor: 25_000,
          },
        ],
      }),
      {
        "GET /payroll/advances": page([dette]),
        "POST /payroll/advances/a-1/repay": { statut: 201, corps: dette },
      },
    );
    const section = await screen.findByRole("region", {
      name: "Sommes à récupérer",
    });
    expect(
      within(section).getByRole("img", {
        name: /^100,00\sUSD récupérés sur 350,00\sUSD$/,
      }),
    ).toBeInTheDocument();
    expect(await within(section).findByText(/référence REC-1/)).toBeInTheDocument();
    await user.click(
      within(section).getByRole("button", {
        name: "Noter un remboursement de Kabila Aline",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Remboursement de Kabila Aline",
    });
    await user.type(within(feuille).getByLabelText("Montant rendu"), "250");
    await user.type(within(feuille).getByLabelText("Référence"), "REC-2");
    await user.click(
      within(feuille).getByRole("button", { name: "Noter le remboursement" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({ amount_minor: 25_000, reference: "REC-2" });
    expect(
      appels.mock.calls.some(([a]) => a.recherche.get("origin_run_id") === "c-1"),
    ).toBe(true);
  });
});
