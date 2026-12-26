/** Échéancier accordé à une famille : le proposer, le corriger, le retirer (US-13-06). */

import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dansDesMois, partsEgales } from "@/features/finance/echeancier";
import { FicheFacture } from "@/features/finance/fiche-facture";
import type { FactureDetaillee } from "@/features/finance/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

/** 100,01 USD facturés, 33,34 payés : 66,67 restent dus. */
const FACTURE: FactureDetaillee = {
  id: "x-1",
  number: "FAC-2026-00001",
  student: { id: "e-1", matricule: "ELV-2026-00001", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re A" },
  year: { id: "a-2026", name: "2026-2027" },
  issue_date: "2026-10-01",
  due_date: "2027-02-22",
  next_due_date: "2026-11-30",
  currency: "USD",
  subtotal_minor: 10_001,
  discount_minor: 0,
  total_minor: 10_001,
  credited_minor: 0,
  paid_minor: 3_334,
  balance_minor: 6_667,
  overdue_minor: 1_667,
  overdue: true,
  status: "partially_paid",
  void_reason: null,
  voided_at: null,
  created_at: "2026-10-01T09:00:00Z",
  version: 3,
  lines: [
    {
      id: "l-1",
      description: "Minerval annuel",
      quantity: 1,
      unit_amount_minor: 10_001,
      discount_minor: 0,
      total_minor: 10_001,
      due_date: "2027-02-22",
      discounts: [],
    },
  ],
  installments: [
    {
      sequence: 1,
      label: "Tranche 1",
      due_date: "2026-11-30",
      amount_minor: 5_001,
      paid_minor: 3_334,
      overdue: true,
    },
    {
      sequence: 2,
      label: "Tranche 2",
      due_date: "2027-02-22",
      amount_minor: 5_000,
      paid_minor: 0,
      overdue: false,
    },
  ],
  payment_plan: null,
  payments: [],
  credit_notes: [],
};
const ECHELONNEE: FactureDetaillee = {
  ...FACTURE,
  version: 4,
  overdue: false,
  overdue_minor: 0,
  next_due_date: "2027-01-15",
  due_date: "2027-03-15",
  installments: [
    ["2027-01-15", 2_223, 2_223],
    ["2027-02-15", 2_222, 777],
    ["2027-03-15", 2_222, 0],
  ].map(([due_date, amount_minor, paid_minor], rang) => ({
    sequence: rang + 1,
    label: `Échéance ${rang + 1}`,
    due_date: due_date as string,
    amount_minor: amount_minor as number,
    paid_minor: paid_minor as number,
    overdue: false,
  })),
  payment_plan: {
    amount_minor: 6_667,
    reason: "Perte d'emploi du père",
    granted_at: "2026-12-26T09:00:00Z",
    granted_by: { user_id: "u-9", label: "Grâce Kalala" },
  },
};
const CHEMIN = "/finance/invoices/x-1/payment-plan";
const COMPTABLE = { permissions: ["invoice.read", "fee.manage"] };

function ouvrir(session: { permissions: string[] } = COMPTABLE) {
  rendreEcran(<FicheFacture id="x-1" />, { url: "/finances/factures/x-1", session });
}

async function ouvrirFeuille(
  user: ReturnType<typeof userEvent.setup>,
  bouton = "Accorder un échéancier",
) {
  await user.click(await screen.findByRole("button", { name: bouton }));
  return screen.findByRole("dialog");
}

const dates = (feuille: HTMLElement) =>
  within(feuille)
    .getAllByLabelText(/^Échéance \d+$/)
    .map((champ) => (champ as HTMLInputElement).value);
const montants = (feuille: HTMLElement) =>
  within(feuille)
    .getAllByLabelText("Montant (USD)")
    .map((champ) => (champ as HTMLInputElement).value);
const ecritures = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([appel]) => appel).filter((appel) => appel.chemin === CHEMIN);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-25T10:00:00Z") });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("proposition", () => {
  it("partage le solde en parts égales, le reste sur la première", () => {
    expect(partsEgales(6_667, 3)).toEqual([2_223, 2_222, 2_222]);
    expect(partsEgales(20_000, 3)).toEqual([6_668, 6_666, 6_666]);
    expect(partsEgales(66_667, 24).reduce((somme, part) => somme + part, 0)).toBe(66_667);
  });

  it("avance de mois en mois, au dernier jour quand le mois est plus court", () => {
    expect([0, 1, 2, 3].map((n) => dansDesMois("2026-12-31", n))).toEqual([
      "2026-12-31",
      "2027-01-31",
      "2027-02-28",
      "2027-03-31",
    ]);
  });
});

describe("accorder un échéancier", () => {
  it("propose des montants égaux, laisse les corriger et envoie le total exact", async () => {
    const user = userEvent.setup();
    let accorde = false;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: accorde ? ECHELONNEE : FACTURE }),
      [`POST ${CHEMIN}`]: () => {
        accorde = true;
        return { statut: 201, corps: ECHELONNEE };
      },
    });
    ouvrir();
    const feuille = await ouvrirFeuille(user);
    expect(feuille).toHaveTextContent(/Il reste 66,67.USD à payer/);
    // Trois mois à partir du mois prochain, le centime en plus sur la première.
    expect(dates(feuille)).toEqual(["2027-01-25", "2027-02-25", "2027-03-25"]);
    expect(montants(feuille)).toEqual(["22,23", "22,22", "22,22"]);
    const reste = within(feuille).getByRole("status");
    expect(reste).toHaveTextContent(/^Tout est réparti : 66,67.USD\.$/);

    await user.click(within(feuille).getByRole("combobox", { name: "Nombre d'échéances" }));
    await user.click(await screen.findByRole("option", { name: "2" }));
    expect(montants(feuille)).toEqual(["33,34", "33,33"]);
    const premiere = within(feuille).getByLabelText("Première date");
    await user.clear(premiere);
    await user.type(premiere, "2027-01-15");
    expect(dates(feuille)).toEqual(["2027-01-15", "2027-02-15"]);

    // Un montant corrigé : ce qui reste à placer se voit aussitôt.
    const [montant] = within(feuille).getAllByLabelText("Montant (USD)");
    await user.clear(montant!);
    await user.type(montant!, "20");
    expect(reste).toHaveTextContent(/^Il reste 13,34.USD à répartir sur 66,67.USD\.$/);
    await user.clear(montant!);
    await user.type(montant!, "40");
    expect(reste).toHaveTextContent(/^6,66.USD de trop : il reste 66,67.USD à payer\.$/);

    await user.type(within(feuille).getByLabelText("Motif"), "Perte d'emploi du père");
    const valider = within(feuille).getByRole("button", { name: "Accorder l'échéancier" });
    await user.click(valider);
    expect(
      await within(feuille).findAllByText(/Le total des échéances doit être de 66,67.USD\./),
    ).not.toHaveLength(0);
    expect(ecritures(appels)).toHaveLength(0);

    const second = within(feuille).getAllByLabelText("Montant (USD)")[1]!;
    await user.clear(second);
    await user.type(second, "26,67");
    await user.click(valider);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const [envoi] = ecritures(appels);
    expect(envoi!.corps).toEqual({
      installments: [
        { due_date: "2027-01-15", amount_minor: 4_000 },
        { due_date: "2027-02-15", amount_minor: 2_667 },
      ],
      reason: "Perte d'emploi du père",
      version: 3,
    });
    expect(envoi!.entetes.get("Idempotency-Key")).toBeTruthy();
    expect(
      await screen.findByRole("heading", { name: "Échéancier accordé" }),
    ).toBeInTheDocument();
  });

  it("refuse une date passée ou qui ne suit pas la précédente, sans appeler l'API", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ "GET /finance/invoices/x-1": { corps: FACTURE } });
    ouvrir();
    const feuille = await ouvrirFeuille(user);
    const [premiere, , derniere] = within(feuille).getAllByLabelText(/^Échéance \d+$/);
    await user.clear(premiere!);
    await user.type(premiere!, "2026-12-24");
    await user.clear(derniere!);
    await user.type(derniere!, "2027-02-25");
    await user.type(within(feuille).getByLabelText("Motif"), "Perte d'emploi du père");
    await user.click(
      within(feuille).getByRole("button", { name: "Accorder l'échéancier" }),
    );
    expect(
      await within(feuille).findAllByText("Cette date est déjà passée."),
    ).not.toHaveLength(0);
    expect(
      within(feuille).getAllByText("Cette date doit suivre la précédente."),
    ).not.toHaveLength(0);
    expect(ecritures(appels)).toHaveLength(0);
  });

  it("laisse taper l'année chiffre par chiffre dans la première date", async () => {
    const user = userEvent.setup();
    simulerApi({ "GET /finance/invoices/x-1": { corps: FACTURE } });
    ouvrir();
    const feuille = await ouvrirFeuille(user);
    const premiere = within(feuille).getByLabelText("Première date");
    // Le navigateur rend une date complète dès le premier chiffre : la réécrire
    // effacerait la frappe en cours.
    for (const date of ["0002-01-15", "0020-01-15", "0202-01-15", "2027-01-15"]) {
      fireEvent.change(premiere, { target: { value: date } });
      expect(premiere).toHaveValue(date);
    }
    expect(dates(feuille)).toEqual(["2027-01-15", "2027-02-15", "2027-03-15"]);
  });

  it("montre sous son champ une date à plus de trois ans, sans appeler l'API", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ "GET /finance/invoices/x-1": { corps: FACTURE } });
    ouvrir();
    const feuille = await ouvrirFeuille(user);
    const derniere = within(feuille).getByLabelText("Échéance 3");
    fireEvent.change(derniere, { target: { value: "2072-03-25" } });
    await user.type(within(feuille).getByLabelText("Motif"), "Perte d'emploi du père");
    const valider = within(feuille).getByRole("button", { name: "Accorder l'échéancier" });
    await user.click(valider);
    await waitFor(() =>
      expect(derniere).toHaveAccessibleDescription("Cette date est à plus de trois ans."),
    );
    expect(ecritures(appels)).toHaveLength(0);
  });

  it.each([
    ["Accorder un échéancier", "Accorder l'échéancier", "Motif", "POST", FACTURE],
    ["Retirer l'échéancier", "Retirer l'échéancier", "Motif du retrait", "DELETE", ECHELONNEE],
  ])(
    "dit pourquoi c'est refusé quand un collègue a soldé la facture : %s",
    async (bouton, valider, motif, methode, avant) => {
      const user = userEvent.setup();
      const refus = "Cette facture est soldée : il ne reste rien à échelonner.";
      let soldee = false;
      simulerApi({
        "GET /finance/invoices/x-1": () => ({
          // Soldée par un avoir entier, elle n'a même plus d'échéance.
          corps: soldee
            ? { ...avant, version: 9, status: "paid", balance_minor: 0, installments: [] }
            : avant,
        }),
        [`${methode} ${CHEMIN}`]: () => {
          soldee = true;
          return {
            statut: 409,
            corps: { code: "INVOICE_ALREADY_PAID", message: refus, details: [] },
          };
        },
      });
      ouvrir();
      const panneau = await ouvrirFeuille(user, bouton);
      await user.type(within(panneau).getByLabelText(motif), "Accord de la direction");
      await user.click(within(panneau).getByRole("button", { name: valider }));
      expect(await screen.findByText(refus)).toBeVisible();
      await user.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(screen.queryByRole("button", { name: /échéancier/i })).not.toBeInTheDocument();
    },
  );

  it("relit la facture quand un paiement est arrivé pendant la saisie", async () => {
    const user = userEvent.setup();
    const payee = { ...FACTURE, version: 5, paid_minor: 5_001, balance_minor: 5_000 };
    let conflit = false;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: conflit ? payee : FACTURE }),
      [`POST ${CHEMIN}`]: () => {
        conflit = true;
        return {
          statut: 409,
          corps: { code: "VERSION_CONFLICT", message: "Périmée.", details: [] },
        };
      },
    });
    ouvrir();
    const feuille = await ouvrirFeuille(user);
    await user.type(within(feuille).getByLabelText("Motif"), "Perte d'emploi du père");
    await user.click(
      within(feuille).getByRole("button", { name: "Accorder l'échéancier" }),
    );
    expect(
      await within(feuille).findByText(/La facture a changé pendant votre saisie\./),
    ).toBeInTheDocument();
    // La saisie reste ; le nouveau solde montre ce qui est en trop.
    await waitFor(() =>
      expect(within(feuille).getByText(/de trop/)).toHaveTextContent(
        /^16,67.USD de trop : il reste 50,00.USD à payer\.$/,
      ),
    );
    expect(ecritures(appels)[0]!.corps).toMatchObject({ version: 3 });
  });
});

describe("échéancier en vigueur", () => {
  it("montre qui l'a accordé, pourquoi, et l'état de chaque date", async () => {
    simulerApi({ "GET /finance/invoices/x-1": { corps: ECHELONNEE } });
    ouvrir();
    const section = (
      await screen.findByRole("heading", { name: "Échéancier accordé" })
    ).closest("section")!;
    expect(section).toHaveTextContent(
      "Le 26/12/2026, par Grâce Kalala. Motif : Perte d'emploi du père",
    );
    const lignes = within(section).getAllByRole("row").slice(1);
    expect(lignes.map((ligne) => ligne.textContent)).toEqual([
      expect.stringMatching(/Échéance 115\/01\/202722,23.USDRéglée/),
      expect.stringMatching(/Échéance 215\/02\/202722,22.USDÀ venir/),
      expect.stringMatching(/Échéance 315\/03\/202722,22.USDÀ venir/),
    ]);
    expect(
      within(lignes[1]!).getByRole("img", { name: /^7,77.USD réglés sur 22,22.USD$/ }),
    ).toBeInTheDocument();
    // La date de chaque frais ne compte plus : elle disparaît.
    const frais = screen.getByRole("table", { name: "Lignes de la facture" });
    expect(within(frais).queryByText("22/02/2027")).not.toBeInTheDocument();
  });

  it("se retire avec un motif et rend les dates des frais", async () => {
    const user = userEvent.setup();
    let retire = false;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: retire ? FACTURE : ECHELONNEE }),
      [`DELETE ${CHEMIN}`]: () => {
        retire = true;
        return { corps: FACTURE };
      },
    });
    ouvrir();
    const dialogue = await ouvrirFeuille(user, "Retirer l'échéancier");
    expect(dialogue).toHaveTextContent("Une date déjà passée comptera comme un retard.");
    const retirer = within(dialogue).getByRole("button", { name: "Retirer l'échéancier" });
    await user.click(retirer);
    expect(
      await within(dialogue).findAllByText("Expliquez ce retrait en quelques mots."),
    ).not.toHaveLength(0);
    await user.type(within(dialogue).getByLabelText("Motif du retrait"), "Situation rétablie");
    await user.click(retirer);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(ecritures(appels)).toMatchObject([
      { methode: "DELETE", corps: { reason: "Situation rétablie", version: 4 } },
    ]);
    expect(await screen.findByRole("heading", { name: "Échéancier" })).toBeInTheDocument();
  });

  it.each([
    ["sans le droit de gérer les frais", FACTURE, { permissions: ["invoice.read"] }],
    [
      "sur une facture soldée",
      { ...FACTURE, status: "paid" as const, balance_minor: 0 },
      COMPTABLE,
    ],
    ["sur un brouillon", { ...FACTURE, status: "draft" as const }, COMPTABLE],
    ["sur une facture annulée", { ...FACTURE, status: "void" as const }, COMPTABLE],
  ])("ne se propose pas %s", async (_cas, facture, session) => {
    simulerApi({ "GET /finance/invoices/x-1": { corps: facture } });
    ouvrir(session);
    await screen.findByRole("heading", { name: "Échéancier" });
    expect(
      screen.queryByRole("button", { name: /échéancier/i }),
    ).not.toBeInTheDocument();
  });
});
