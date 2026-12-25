import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranFactures } from "@/features/abonnements/factures";
import { FicheFacture } from "@/features/abonnements/fiche-facture";
import type { FactureARegler } from "@/features/abonnements/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const FACTURE: FactureARegler = {
  id: "f-1",
  number: "FS-2026-00012",
  subscription_id: "a-1",
  tenant: { id: "t-9", name: "Institut Lumière" },
  description: "Abonnement Essentielle",
  period_start: "2026-12-01",
  period_end: "2026-12-31",
  issue_date: "2026-12-01",
  due_date: "2026-12-11",
  currency: "USD",
  amount_minor: 10_000,
  credited_minor: 0,
  paid_minor: 0,
  balance_minor: 10_000,
  status: "issued",
  overdue: true,
  paid_at: null,
  version: 1,
  payments: [],
  credit_notes: [],
  settlement: {
    currency: "CDF",
    balance_minor: 285_000,
    exchange_rate: {
      id: "x-1",
      rate: "2850.00000000",
      effective_at: "2026-12-24T08:00:00Z",
      source: "Banque centrale",
    },
  },
};
const COMPTABLE = {
  platform_permissions: ["saas.billing.read", "saas.billing.manage"],
};

afterEach(() => vi.unstubAllGlobals());

async function ouvrirReglement(user: ReturnType<typeof userEvent.setup>) {
  await user.click(
    await screen.findByRole("button", { name: "Enregistrer un règlement" }),
  );
  return screen.findByRole("dialog", { name: "Enregistrer un règlement" });
}

describe("facturation de la plateforme", () => {
  it("affiche un total par devise, sans les additionner", async () => {
    simulerApi({
      "GET /platform/invoices": {
        corps: {
          items: [FACTURE],
          page: 1,
          page_size: 25,
          total: 1,
          currency_totals: [
            { currency: "CDF", outstanding_minor: 90_000, overdue_minor: 0 },
            { currency: "USD", outstanding_minor: 10_000, overdue_minor: 10_000 },
          ],
        },
      },
    });
    rendreEcran(<EcranFactures />, { url: "/plateforme/factures", session: COMPTABLE });
    expect(await screen.findByText(/100,00 USD à recevoir/)).toBeInTheDocument();
    expect(screen.getByText(/90\s000 CDF à recevoir/)).toBeInTheDocument();
    expect(screen.getByText(/dont 100,00 USD en retard/)).toBeInTheDocument();
    const tableau = screen.getByRole("table", { name: "Factures de la plateforme" });
    expect(
      within(tableau).getByRole("link", { name: "FS-2026-00012" }),
    ).toHaveAttribute("href", "/plateforme/factures/f-1");
    expect(within(tableau).getByText("En retard")).toBeInTheDocument();
  });

  it("propose le solde converti par le serveur et envoie le taux vu, avec une clé", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/invoices/f-1": { corps: FACTURE },
      "POST /platform/invoices/f-1/payments": {
        statut: 201,
        corps: { invoice: { ...FACTURE, status: "paid" } },
      },
    });
    rendreEcran(<FicheFacture id="f-1" />, {
      url: "/plateforme/factures/f-1",
      session: COMPTABLE,
    });
    const panneau = await ouvrirReglement(user);
    expect(within(panneau).getByLabelText("Montant reçu")).toHaveValue("100,00");
    await user.click(within(panneau).getByRole("radio", { name: "CDF" }));
    await waitFor(() =>
      expect(within(panneau).getByLabelText("Montant reçu")).toHaveValue("285000"),
    );
    expect(within(panneau).getByText(/1 USD = 2\s850 CDF/)).toBeInTheDocument();
    await user.click(within(panneau).getByLabelText("Mode de règlement"));
    await user.click(await screen.findByRole("option", { name: "Espèces" }));
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer le règlement" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      amount_minor: 285_000,
      currency: "CDF",
      exchange_rate_id: "x-1",
      method: "cash",
      reference: null,
    });
    expect(envoi.entetes.get("idempotency-key")).toBeTruthy();
  });

  it("exige une référence hors espèces et bloque les francs sans taux", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/invoices/f-1": { corps: { ...FACTURE, settlement: null } },
    });
    rendreEcran(<FicheFacture id="f-1" />, {
      url: "/plateforme/factures/f-1",
      session: COMPTABLE,
    });
    const panneau = await ouvrirReglement(user);
    const envoyer = within(panneau).getByRole("button", {
      name: "Enregistrer le règlement",
    });
    await user.click(within(panneau).getByLabelText("Mode de règlement"));
    await user.click(await screen.findByRole("option", { name: "Virement" }));
    await user.click(envoyer);
    expect(
      (await within(panneau).findAllByText("Indiquez la référence de l'opération."))
        .length,
    ).toBeGreaterThan(0);
    await user.click(within(panneau).getByRole("radio", { name: "CDF" }));
    expect(
      await within(panneau).findByText("Aucun taux de change n'est en vigueur."),
    ).toBeInTheDocument();
    expect(envoyer).toBeDisabled();
    expect(appels.mock.calls.every(([appel]) => appel.methode === "GET")).toBe(true);
  });

  it("n'offre aucune écriture en lecture seule, ni règlement sur une facture soldée", async () => {
    simulerApi({ "GET /platform/invoices/f-1": { corps: FACTURE } });
    const { unmount } = rendreEcran(<FicheFacture id="f-1" />, {
      url: "/plateforme/factures/f-1",
      session: { platform_permissions: ["saas.billing.read"] },
    });
    await screen.findByRole("heading", { level: 1, name: "Facture FS-2026-00012" });
    expect(
      screen.queryByRole("button", { name: "Enregistrer un règlement" }),
    ).not.toBeInTheDocument();
    unmount();

    simulerApi({
      "GET /platform/invoices/f-1": {
        corps: {
          ...FACTURE,
          status: "paid",
          overdue: false,
          paid_minor: 10_000,
          credited_minor: 1_000,
          balance_minor: -1_000,
        },
      },
    });
    rendreEcran(<FicheFacture id="f-1" />, {
      url: "/plateforme/factures/f-1",
      session: COMPTABLE,
    });
    expect(await screen.findByText("Trop-perçu à restituer")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Enregistrer un règlement" }),
    ).not.toBeInTheDocument();
  });
});
