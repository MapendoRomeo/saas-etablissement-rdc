/** Liste des factures, soldes par élève et fiche (US-13-02, US-13-07). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FicheFacture } from "@/features/finance/fiche-facture";
import { EcranFactures } from "@/features/finance/liste-factures";
import { rendreEcran, simulerApi } from "../aide/ecran";

const FACTURE = {
  id: "x-1",
  number: "FAC-2026-00001",
  student: { id: "e-1", matricule: "ELV-2026-00001", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re A" },
  year: { id: "a-2026", name: "2026-2027" },
  issue_date: "2026-10-01",
  due_date: "2027-02-22",
  next_due_date: "2026-11-15",
  currency: "USD",
  subtotal_minor: 12_000,
  discount_minor: 2_000,
  total_minor: 10_000,
  paid_minor: 0,
  balance_minor: 10_000,
  overdue_minor: 6_000,
  overdue: true,
  status: "issued",
  void_reason: null,
  voided_at: null,
  created_at: "2026-10-01T09:00:00Z",
  version: 2,
};
const DETAIL = {
  ...FACTURE,
  lines: [
    {
      id: "l-1",
      description: "Minerval annuel",
      quantity: 1,
      unit_amount_minor: 12_000,
      discount_minor: 2_000,
      total_minor: 10_000,
      discounts: [
        { discount_id: "d-1", amount_minor: 2_000, percentage: null, reason: "Fratrie" },
      ],
    },
  ],
  installments: [
    { sequence: 1, label: "1re tranche", due_date: "2026-11-15", amount_minor: 6_000, paid_minor: 0, overdue: true },
    { sequence: 2, label: "2e tranche", due_date: "2027-02-22", amount_minor: 4_000, paid_minor: 0, overdue: false },
  ],
  payments: [],
  issued_by: { user_id: "u-9", label: "Grâce Kalala" },
};
const PAGE = {
  items: [FACTURE],
  page: 1,
  page_size: 25,
  total: 1,
  totals: [
    { currency: "USD", invoice_count: 1, total_minor: 10_000, balance_minor: 10_000, overdue_minor: 6_000 },
    { currency: "CDF", invoice_count: 1, total_minor: 20_000, balance_minor: 15_000, overdue_minor: 0 },
  ],
};
const COMPTABLE = {
  permissions: ["invoice.read", "invoice.create", "invoice.update", "invoice.void", "academic.class.read"],
};
const CLASSES = { "GET /academics/classes": { corps: { items: [{ id: "c-1", display_name: "1re A" }] } } };

afterEach(() => vi.unstubAllGlobals());

describe("liste des factures", () => {
  it("annonce le reste dû par devise, sans jamais les additionner", async () => {
    const appels = simulerApi({ ...CLASSES, "GET /finance/invoices": { corps: PAGE } });
    rendreEcran(<EcranFactures />, { url: "/finances/factures", session: COMPTABLE });
    const tableau = await screen.findByRole("table", { name: "Factures de l'année" });
    expect(within(tableau).getByRole("link", { name: "Kabila Aline" })).toHaveAttribute(
      "href",
      "/finances/factures/x-1",
    );
    expect(within(tableau).getByText("En retard")).toBeInTheDocument();
    const resume = screen.getByText(/Reste à encaisser/);
    expect(resume).toHaveTextContent(/100,00.USD, dont 60,00.USD en retard · 15.000.CDF/);
    expect(appels.mock.calls.at(-1)![0].recherche.get("year_id")).toBe("a-2026");
  });

  it("filtre les retards et passe aux soldes par élève", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...CLASSES,
      "GET /finance/invoices": { corps: PAGE },
      "GET /finance/balances": {
        corps: {
          items: [
            {
              student: FACTURE.student,
              class: FACTURE.class,
              oldest_due_date: "2026-11-15",
              currency_totals: [
                { currency: "USD", invoiced_minor: 10_000, paid_minor: 0, balance_minor: 10_000, overdue_minor: 6_000 },
                { currency: "CDF", invoiced_minor: 20_000, paid_minor: 5_000, balance_minor: 15_000, overdue_minor: 0 },
              ],
            },
          ],
          page: 1,
          page_size: 25,
          total: 1,
        },
      },
    });
    rendreEcran(<EcranFactures />, { url: "/finances/factures", session: COMPTABLE });
    await user.click(await screen.findByRole("combobox", { name: "Échéances" }));
    await user.click(await screen.findByRole("option", { name: "en retard" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("overdue")).toBe("true"),
    );
    await user.click(screen.getByRole("tab", { name: "Soldes par élève" }));
    const tableau = await screen.findByRole("table", {
      name: "Élèves dont un solde reste à payer",
    });
    expect(within(tableau).getByText(/^100,00.USD$/)).toBeInTheDocument();
    expect(within(tableau).getByText(/^15.000.CDF$/)).toBeInTheDocument();
  });

  it("ne propose de facturer qu'avec la permission", async () => {
    simulerApi({
      ...CLASSES,
      "GET /finance/invoices": { corps: { ...PAGE, items: [], total: 0, totals: [] } },
    });
    const { unmount } = rendreEcran(<EcranFactures />, {
      url: "/finances/factures",
      session: { permissions: ["invoice.read"] },
    });
    expect(await screen.findByText("Aucune facture pour cette année.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Facturer des frais" })).not.toBeInTheDocument();
    unmount();
    rendreEcran(<EcranFactures />, { url: "/finances/factures", session: COMPTABLE });
    expect(
      (await screen.findAllByRole("link", { name: "Facturer des frais" })).length,
    ).toBeGreaterThan(0);
  });
});

describe("fiche d'une facture", () => {
  it("montre remises, échéances et situation", async () => {
    simulerApi({ "GET /finance/invoices/x-1": { corps: DETAIL } });
    rendreEcran(<FicheFacture id="x-1" />, { url: "/finances/factures/x-1", session: COMPTABLE });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Facture FAC-2026-00001" }),
    ).toBeInTheDocument();
    const lignes = screen.getByRole("table", { name: "Lignes de la facture" });
    expect(within(lignes).getByText(/Remise.*−20,00.USD.*Fratrie/)).toBeInTheDocument();
    const echeances = screen.getByRole("table", { name: "Échéances de la facture" });
    expect(within(echeances).getByText("En retard")).toBeInTheDocument();
    expect(within(echeances).getByText("À venir")).toBeInTheDocument();
    expect(screen.getByText("01/10/2026 par Grâce Kalala")).toBeInTheDocument();
    // Une facture émise ne se modifie pas.
    expect(screen.queryByRole("button", { name: "Émettre la facture" })).not.toBeInTheDocument();
  });

  it("annule avec un motif, et affiche le refus de l'API", async () => {
    const user = userEvent.setup();
    let refus = true;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": { corps: DETAIL },
      "POST /finance/invoices/x-1/void": () =>
        refus
          ? {
              statut: 409,
              corps: { code: "INVOICE_HAS_PAYMENTS", message: "Annulez d'abord le paiement.", details: [] },
            }
          : { corps: { ...DETAIL, status: "void" } },
    });
    rendreEcran(<FicheFacture id="x-1" />, { url: "/finances/factures/x-1", session: COMPTABLE });
    await user.click(await screen.findByRole("button", { name: "Autres actions sur la facture" }));
    await user.click(await screen.findByRole("menuitem", { name: "Annuler la facture" }));
    const dialogue = await screen.findByRole("dialog");
    const confirmer = within(dialogue).getByRole("button", { name: "Annuler la facture" });
    await user.click(confirmer);
    expect(
      await within(dialogue).findByText("Un champ est à corriger."),
    ).toBeInTheDocument();
    await user.type(within(dialogue).getByLabelText("Motif de l'annulation"), "Mauvais grade");
    await user.click(confirmer);
    expect(await within(dialogue).findByText("Annulez d'abord le paiement.")).toBeInTheDocument();
    refus = false;
    await user.click(confirmer);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.filter(([a]) => a.methode === "POST").at(-1)![0].corps).toEqual({
      reason: "Mauvais grade",
    });
  });

  it("émet un brouillon après confirmation, et cache l'annulation sans droit", async () => {
    const user = userEvent.setup();
    const brouillon = { ...DETAIL, number: null, status: "draft", overdue: false, overdue_minor: 0, issue_date: null };
    const appels = simulerApi({
      "GET /finance/invoices/x-1": { corps: brouillon },
      "POST /finance/invoices/x-1/issue": { corps: DETAIL },
    });
    rendreEcran(<FicheFacture id="x-1" />, {
      url: "/finances/factures/x-1",
      session: { permissions: ["invoice.read", "invoice.update"] },
    });
    await user.click(await screen.findByRole("button", { name: "Émettre la facture" }));
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(within(dialogue).getByRole("button", { name: "Émettre la facture" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.some(([a]) => a.chemin.endsWith("/issue"))).toBe(true);
    await user.click(screen.getByRole("button", { name: "Autres actions sur la facture" }));
    expect(screen.queryByRole("menuitem", { name: "Annuler la facture" })).not.toBeInTheDocument();
  });

  it("dit clairement qu'une facture est introuvable", async () => {
    simulerApi({
      "GET /finance/invoices/x-9": { statut: 404, corps: { code: "NOT_FOUND", message: "Facture introuvable." } },
    });
    rendreEcran(<FicheFacture id="x-9" />, { session: COMPTABLE });
    expect(await screen.findByText("Cette facture est introuvable.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Réessayer" })).not.toBeInTheDocument();
  });
});
