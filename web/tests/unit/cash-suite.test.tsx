/** Date de réception, année clôturée, reçu d'un remboursement, avances, deux accords. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfigurationCaisse } from "@/features/cash/configuration-caisse";
import { EcranDepenses } from "@/features/cash/depenses";
import { FichePaiement } from "@/features/cash/fiche-paiement";
import { EcranPaiements } from "@/features/cash/journal";
import type { Depense, PaiementDetaille, Remboursement } from "@/features/cash/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const page = (items: unknown[], extra: object = {}) => ({
  corps: { items, page: 1, page_size: 25, total: items.length, ...extra },
});
const envois = (appels: ReturnType<typeof simulerApi>, chemin: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode !== "GET" && appel.chemin === chemin);

const ALINE = { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" };
const PAIEMENT: PaiementDetaille = {
  id: "p-1",
  number: "PAI-2026-00001",
  status: "validated",
  paid_at: "2026-12-23T11:00:00Z",
  recorded_at: "2026-12-24T09:12:00Z",
  year: { id: "a-2026", name: "2026-2027", status: "active" },
  student: ALINE,
  class: { id: "k-1", display_name: "1re A" },
  payer_name: "Kabila Irène",
  payer_type: "guardian",
  amount_minor: 5_000,
  currency: "USD",
  base_amount_minor: 5_000,
  base_currency: "USD",
  method: { id: "m-1", name: "Virement", kind: "transfer" },
  reference: "VIR-7",
  cashier: { user_id: "u-2", label: "Grâce Kalala" },
  receipt: { id: "r-1", number: "REC-2026-00001" },
  refunded_minor: 0,
  cash_register: null,
  cash_session: null,
  exchange_rate: null,
  reversed_at: null,
  reversal_reason: null,
  reversed_by: null,
  allocations: [],
  credit: null,
  refunds: [],
  refundable_minor: 5_000,
  reversible: true,
};
const GESTION = {
  permissions: ["payment.read", "payment.create", "payment.update", "payment.refund"],
};

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x", revokeObjectURL: () => {} }));
});
afterEach(() => vi.unstubAllGlobals());

describe("paiement reçu avant sa saisie", () => {
  it("dit les deux dates et qui a payé, sans heure inventée", async () => {
    simulerApi({ "GET /finance/payments/p-1": { corps: PAIEMENT } });
    rendreEcran(<FichePaiement id="p-1" />, { url: "/finances/paiements/p-1", session: GESTION });
    const valeur = (libelle: string) =>
      screen.getByText(libelle).closest("div")!.textContent;
    await screen.findByRole("heading", { level: 1, name: "Paiement PAI-2026-00001" });
    expect(valeur("Argent reçu le")).toContain("23/12/2026");
    expect(valeur("Enregistré le")).toContain("24/12/2026");
    expect(valeur("Payeur")).toContain("Kabila Irène, parent");
    expect(screen.queryByText(/12:00/)).not.toBeInTheDocument();
  });
});

describe("paiement d'une année clôturée", () => {
  it("ne s'annule plus et dit ce qui peut encore être rendu", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /finance/payments/p-1": {
        corps: {
          ...PAIEMENT,
          year: { id: "a-2025", name: "2025-2026", status: "closed" },
          reversible: false,
          refundable_minor: 1_000,
        },
      },
    });
    rendreEcran(<FichePaiement id="p-1" />, { url: "/finances/paiements/p-1", session: GESTION });
    expect(await screen.findByText("L'année 2025-2026 est clôturée")).toBeInTheDocument();
    expect(screen.getByText(/Seule son avance non utilisée, 10,00.USD/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Actions pour PAI-2026-00001" }));
    expect((await screen.findAllByRole("menuitem")).map((action) => action.textContent)).toEqual([
      "Demander un remboursement",
    ]);
  });
});

describe("remboursement", () => {
  const APPROUVE: Remboursement = {
    id: "b-1",
    number: "RMB-1",
    status: "approved",
    amount_minor: 2_000,
    currency: "USD",
    base_amount_minor: 2_000,
    base_currency: "USD",
    reason: "Départ de l'élève",
    created_at: "2026-12-24T08:00:00Z",
    payment: { id: "p-1", number: "PAI-1", amount_minor: 5_000, currency: "USD" },
    student: ALINE,
    requested_by: { user_id: "u-9", label: "Henri Ngoy" },
    decided_by: { user_id: "u-2", label: "Grâce Kalala" },
    decided_at: "2026-12-24T09:00:00Z",
    decision_note: null,
    paid_by: null,
    paid_at: null,
    payer_name: "Kabila Irène",
    beneficiary_name: null,
    method: null,
    reference: null,
    cash_register: null,
  };

  it("se verse à une personne nommée, puis donne son reçu", async () => {
    const user = userEvent.setup();
    const verse = {
      ...APPROUVE,
      status: "paid",
      paid_at: "2026-12-26T08:00:00Z",
      beneficiary_name: "Mwamba Joseph",
      method: { id: "m-1", name: "Virement", kind: "transfer" },
    };
    const appels = simulerApi({
      "GET /finance/refunds": page([APPROUVE]),
      "GET /finance/payment-methods": {
        corps: {
          items: [{ id: "m-1", code: "VIR", name: "Virement", kind: "transfer", requires_reference: false, active: true, used: true, version: 1 }],
        },
      },
      "GET /finance/cash-registers": { corps: { items: [] } },
      "POST /finance/refunds/b-1/pay": { corps: verse },
      "GET /finance/refunds/b-1/pdf": () => new Response("%PDF-1.7"),
    });
    rendreEcran(<EcranPaiements />, {
      url: "/finances/paiements?onglet=remboursements",
      session: GESTION,
    });
    await user.click((await screen.findAllByRole("button", { name: "Kabila Aline" }))[0]!);
    expect(screen.queryByRole("button", { name: "Télécharger le reçu" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Verser" }));
    const beneficiaire = await screen.findByLabelText("Remis à");
    expect(beneficiaire).toHaveValue("Kabila Irène");
    await user.clear(beneficiaire);
    await user.type(beneficiaire, "Mwamba Joseph");
    await user.click(screen.getByRole("button", { name: /^Verser 20,00/ }));
    await user.click(await screen.findByRole("button", { name: "Télécharger le reçu" }));
    expect(screen.getByText("Mwamba Joseph")).toBeInTheDocument();
    expect(envois(appels, "/finance/refunds/b-1/pay")[0]!.corps).toEqual({
      payment_method_id: "m-1",
      cash_register_id: null,
      reference: null,
      beneficiary_name: "Mwamba Joseph",
    });
    await waitFor(() =>
      expect(appels.mock.calls.some(([a]) => a.chemin === "/finance/refunds/b-1/pdf")).toBe(true),
    );
  });
});

describe("avances des familles", () => {
  it("se totalisent et mènent à la facture à régler", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/payments": page([], { totals: [] }),
      "GET /finance/payment-methods": { corps: { items: [] } },
      "GET /finance/payments/credits": page(
        [
          {
            id: "k-1",
            student: ALINE,
            class: { id: "c-1", display_name: "1re A" },
            payment: { id: "p-1", number: "PAI-1" },
            currency: "USD",
            amount_minor: 5_000,
            remaining_minor: 1_500,
            created_at: "2026-12-20T08:00:00Z",
          },
        ],
        { totals: [{ currency: "USD", count: 1, student_count: 1, remaining_minor: 1_500 }] },
      ),
    });
    rendreEcran(<EcranPaiements />, { url: "/finances/paiements", session: GESTION });
    await user.click(await screen.findByRole("tab", { name: "Avances" }));
    const tableau = await screen.findByRole("table", { name: "Avances des familles" });
    expect(screen.getByText(/L'école garde/)).toHaveTextContent(/L'école garde 15,00.USD pour 1 élève\./);
    expect(within(tableau).getByText(/sur 50,00.USD/)).toBeInTheDocument();
    await user.click(within(tableau).getByRole("button", { name: /Reste à utiliser/ }));
    await waitFor(() =>
      expect(
        appels.mock.calls.map(([a]) => a).filter((a) => a.chemin === "/finance/payments/credits").at(-1)!
          .recherche.get("sort"),
      ).toBe("remaining"),
    );
    await user.click(
      screen.getAllByRole("button", { name: "Actions pour l'avance de Kabila Aline" })[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Utiliser sur une facture" }));
    expect(window.location.pathname + window.location.search).toBe(
      "/finances/paiements/nouveau?eleve=e-1",
    );
  });
});

describe("dépense au-delà du montant choisi par l'école", () => {
  const DEPENSE: Depense = {
    id: "d-1",
    number: "DEP-1",
    status: "submitted",
    version: 2,
    category: { id: "g-1", name: "Entretien" },
    vendor: null,
    description: "Réparation du toit",
    amount_minor: 90_000,
    currency: "USD",
    base_amount_minor: 90_000,
    base_currency: "USD",
    exchange_rate: null,
    expense_date: "2026-12-01",
    created_at: "2026-12-01T08:00:00Z",
    created_by: { user_id: "u-9", label: "Henri Ngoy" },
    approvals_required: 2,
    first_approved_by: null,
    first_approved_at: null,
    decided_by: null,
    decided_at: null,
    decision_note: null,
    paid_by: null,
    paid_at: null,
    method: null,
    reference: null,
    cash_register: null,
    reversed_by: null,
    reversed_at: null,
    reversal_reason: null,
    documents: [],
  };
  const ouvrir = async (depense: object) => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/expenses": page([{ ...DEPENSE, ...depense }], { totals: [] }),
      "GET /finance/expense-categories": { corps: { items: [] } },
      "POST /finance/expenses/d-1/approve": { corps: DEPENSE },
    });
    const ecran = rendreEcran(<EcranDepenses />, {
      url: "/finances/depenses",
      session: { permissions: ["expense.read", "expense.manage"] },
    });
    await user.click((await screen.findAllByRole("button", { name: "Réparation du toit" }))[0]!);
    return { user, appels, ...ecran };
  };
  const moi = { user_id: "u-1", label: "Moi" };

  it("prévient qu'un second accord sera demandé", async () => {
    const { user, appels } = await ouvrir({});
    expect(
      await screen.findByText("Cette dépense demande l'accord de deux personnes."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Approuver 900,00/ }));
    await waitFor(() =>
      expect(envois(appels, "/finance/expenses/d-1/approve")).toHaveLength(1),
    );
  });

  it("refuse les deux accords à une même personne", async () => {
    await ouvrir({ first_approved_by: moi, first_approved_at: "2026-12-02T08:00:00Z" });
    expect(
      await screen.findByText("Une autre personne doit donner le second accord."),
    ).toBeInTheDocument();
    expect(screen.getByText("Premier accord")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Approuver/ })).not.toBeInTheDocument();
  });

  it("ne se corrige plus une fois son année clôturée, et dit pourquoi", async () => {
    await ouvrir({
      status: "paid",
      paid_at: "2026-06-20T08:00:00Z",
      year: { id: "a-2025", name: "2025-2026", status: "closed" },
    });
    expect(await screen.findByText("L'année 2025-2026 est clôturée")).toBeInTheDocument();
    expect(screen.getByText(/elle ne se corrige plus/)).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Corriger par une contre-écriture" }),
    ).not.toBeInTheDocument();
  });

  it("ne s'approuve plus une fois son année clôturée, mais se refuse", async () => {
    await ouvrir({ year: { id: "a-2025", name: "2025-2026", status: "closed" } });
    expect(await screen.findByText(/ne peut plus être approuvée/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Approuver/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Refuser" })).toBeInTheDocument();
  });

  it("dit à son auteur combien de personnes doivent l'approuver", async () => {
    await ouvrir({ created_by: moi });
    expect(
      await screen.findByText("Deux autres personnes doivent approuver cette dépense."),
    ).toBeInTheDocument();
  });
});

describe("catégorie de dépenses", () => {
  it("renvoie la version lue", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/payment-methods": { corps: { items: [] } },
      "GET /finance/cash-registers": { corps: { items: [] } },
      "GET /finance/expense-categories": {
        corps: { items: [{ id: "g-1", code: "ENT", name: "Entretien", active: true, used: true, version: 7 }] },
      },
      "PUT /finance/expense-categories/g-1": { corps: {} },
    });
    rendreEcran(<ConfigurationCaisse />, {
      url: "/configuration/finances?onglet=encaissement",
      session: { permissions: ["fee.manage", "expense.manage", "expense.read"] },
    });
    await user.click((await screen.findAllByRole("button", { name: "Modifier Entretien" }))[0]!);
    const feuille = await screen.findByRole("dialog");
    await user.click(within(feuille).getByRole("button", { name: "Enregistrer la catégorie" }));
    await waitFor(() =>
      expect(envois(appels, "/finance/expense-categories/g-1")[0]?.corps).toEqual({
        name: "Entretien",
        active: true,
        version: 7,
      }),
    );
  });
});
