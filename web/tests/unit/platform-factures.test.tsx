import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AbonnementEtablissement } from "@/features/abonnements/abonnement-etablissement";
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
          collected: [{ currency: "USD", amount_minor: 45_000 }],
        },
      },
    });
    rendreEcran(<EcranFactures />, { url: "/plateforme/factures", session: COMPTABLE });
    expect(await screen.findByText(/100,00 USD à recevoir/)).toBeInTheDocument();
    expect(screen.getByText(/90\s000 CDF à recevoir/)).toBeInTheDocument();
    expect(screen.getByText(/dont 100,00 USD en retard/)).toBeInTheDocument();
    expect(screen.getByText("450,00 USD encaissés ce mois-ci")).toBeInTheDocument();
    const tableau = screen.getByRole("table", { name: "Factures de la plateforme" });
    expect(
      within(tableau).getByRole("link", { name: "FS-2026-00012" }),
    ).toHaveAttribute("href", "/plateforme/factures/f-1");
    expect(within(tableau).getByText("En retard")).toBeInTheDocument();
  });

  it("se limite à une école quand on vient de sa fiche, et le montre", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/invoices": {
        corps: {
          items: [FACTURE],
          page: 1,
          page_size: 25,
          total: 1,
          currency_totals: [],
          collected: [],
        },
      },
    });
    rendreEcran(<EcranFactures />, {
      url: "/plateforme/factures?tenant_id=t-9",
      session: COMPTABLE,
    });
    const retirer = await screen.findByRole("button", { name: "Retirer ce filtre (école)" });
    await waitFor(() =>
      expect(retirer.closest("p")).toHaveTextContent("École : Institut Lumière"),
    );
    expect(appels.mock.calls[0]![0].recherche.get("tenant_id")).toBe("t-9");
    await user.click(retirer);
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("tenant_id")).toBeNull(),
    );
    expect(screen.queryByRole("button", { name: "Retirer ce filtre (école)" })).toBeNull();
  });

  it("dit que la liste des taux s'arrête aux derniers", async () => {
    const user = userEvent.setup();
    const taux = (nombre: number) =>
      Array.from({ length: nombre }, (_, rang) => ({
        ...FACTURE.settlement!.exchange_rate,
        id: `x-${rang}`,
      }));
    let rendus = 50;
    simulerApi({
      "GET /platform/invoices": {
        corps: {
          items: [FACTURE],
          page: 1,
          page_size: 25,
          total: 1,
          currency_totals: [],
          collected: [],
        },
      },
      "GET /platform/invoices/exchange-rates": () => ({
        corps: { current: taux(1)[0], items: taux(rendus), limit: 50 },
      }),
    });
    const phrase =
      "Seuls les 50 derniers taux sont affichés. Un règlement garde le sien, même plus ancien.";
    const { unmount } = rendreEcran(<EcranFactures />, {
      url: "/plateforme/factures",
      session: COMPTABLE,
    });
    await user.click(await screen.findByRole("button", { name: "Taux de change" }));
    expect(await screen.findByText(phrase)).toBeInTheDocument();
    unmount();

    rendus = 3;
    rendreEcran(<EcranFactures />, { url: "/plateforme/factures", session: COMPTABLE });
    await user.click(await screen.findByRole("button", { name: "Taux de change" }));
    await screen.findByRole("table", { name: "Taux de change de la plateforme" });
    expect(screen.queryByText(phrase)).not.toBeInTheDocument();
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

/** Une facture réglée en partie, avec de vrais identifiants : ils font le lien signé. */
const REGLEE: FactureARegler = {
  ...FACTURE,
  id: "0192aaaa-0000-7000-8000-000000000001",
  status: "partially_paid",
  paid_minor: 4_000,
  balance_minor: 6_000,
  payments: [
    {
      id: "0192aaaa-0000-7000-8000-000000000002",
      receipt_number: "RS-2026-00007",
      amount_minor: 4_000,
      currency: "USD",
      invoice_amount_minor: 4_000,
      exchange_rate: null,
      method: "transfer",
      reference: "VIR-42",
      paid_on: "2026-12-12",
    },
  ],
};

describe("factures et reçus imprimés", () => {
  /** Le PDF passe par un lien signé, demandé au moment du clic. */
  const DOCUMENTS = {
    "POST /downloads": {
      statut: 201,
      corps: { url: "/api/v1/downloads/jeton", expires_at: "2026-12-26T08:05:00Z" },
    },
    "GET /downloads/jeton": () =>
      new Response("%PDF-1.7", { headers: { "Content-Type": "application/pdf" } }),
  };
  const enregistrer = vi.fn(() => "blob:document");

  it("télécharge la facture et le reçu depuis la plateforme", async () => {
    const user = userEvent.setup();
    URL.createObjectURL = enregistrer;
    const appels = simulerApi({
      [`GET /platform/invoices/${REGLEE.id}`]: { corps: REGLEE },
      ...DOCUMENTS,
    });
    rendreEcran(<FicheFacture id={REGLEE.id} />, {
      url: `/plateforme/factures/${REGLEE.id}`,
      // Lire la facturation suffit : le super-administrateur télécharge aussi.
      session: { platform_permissions: ["saas.billing.read"] },
    });
    await user.click(await screen.findByRole("button", { name: "Télécharger la facture" }));
    await waitFor(() => expect(enregistrer).toHaveBeenCalledTimes(1));
    await user.click(
      screen.getAllByRole("button", { name: "Télécharger le reçu RS-2026-00007" })[0]!,
    );
    await waitFor(() => expect(enregistrer).toHaveBeenCalledTimes(2));
    const demandes = appels.mock.calls
      .filter(([appel]) => appel.chemin === "/downloads")
      .map(([appel]) => appel.corps);
    expect(demandes).toEqual([
      { path: `/api/v1/platform/invoices/${REGLEE.id}/pdf` },
      { path: `/api/v1/platform/receipts/${REGLEE.payments[0]!.id}/pdf` },
    ]);
    expect(
      screen.queryByRole("button", { name: "Enregistrer un règlement" }),
    ).toBeNull();
  });

  it("laisse l'école télécharger les siens, et lui dit où écrire", async () => {
    const user = userEvent.setup();
    enregistrer.mockClear();
    URL.createObjectURL = enregistrer;
    const appels = simulerApi({
      "GET /subscriptions/current": {
        corps: { subscription: null, support_email: "aide@plateforme.example" },
      },
      "GET /subscriptions/invoices": {
        corps: { items: [REGLEE], page: 1, page_size: 25, total: 1 },
      },
      "GET /subscriptions/support": { corps: { items: [], limit: 100 } },
      ...DOCUMENTS,
    });
    rendreEcran(<AbonnementEtablissement />, {
      url: "/configuration/abonnement",
      session: { permissions: ["tenant.subscription.read"] },
    });
    expect(
      await screen.findByRole("link", { name: "aide@plateforme.example" }),
    ).toHaveAttribute("href", "mailto:aide@plateforme.example");
    await user.click(
      (await screen.findAllByRole("button", { name: "Voir la facture FS-2026-00012" }))[0]!,
    );
    const panneau = await screen.findByRole("dialog", { name: "Facture FS-2026-00012" });
    await user.click(within(panneau).getByRole("button", { name: "Télécharger la facture" }));
    await waitFor(() => expect(enregistrer).toHaveBeenCalledTimes(1));
    await user.click(
      within(panneau).getAllByRole("button", { name: "Télécharger le reçu RS-2026-00007" })[0]!,
    );
    await waitFor(() => expect(enregistrer).toHaveBeenCalledTimes(2));
    expect(
      appels.mock.calls
        .filter(([appel]) => appel.chemin === "/downloads")
        .map(([appel]) => appel.corps),
    ).toEqual([
      { path: `/api/v1/subscriptions/invoices/${REGLEE.id}/pdf` },
      { path: `/api/v1/subscriptions/receipts/${REGLEE.payments[0]!.id}/pdf` },
    ]);
  });

  it("dit qu'un document n'a pas pu être préparé", async () => {
    const user = userEvent.setup();
    simulerApi({
      [`GET /platform/invoices/${REGLEE.id}`]: { corps: REGLEE },
      "POST /downloads": {
        statut: 503,
        corps: { code: "SERVICE_UNAVAILABLE", message: "Service indisponible.", details: [] },
      },
    });
    rendreEcran(<FicheFacture id={REGLEE.id} />, {
      url: `/plateforme/factures/${REGLEE.id}`,
      session: COMPTABLE,
    });
    await user.click(await screen.findByRole("button", { name: "Télécharger la facture" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Le service est momentanément indisponible.",
    );
    expect(screen.getByRole("button", { name: "Télécharger la facture" })).toBeEnabled();
  });
});

describe("tri des factures", () => {
  it("demande l'ordre à l'API, et l'inverse au second clic", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/invoices": {
        corps: {
          items: [FACTURE],
          page: 1,
          page_size: 25,
          total: 1,
          currency_totals: [],
          collected: [],
        },
      },
    });
    rendreEcran(<EcranFactures />, { url: "/plateforme/factures", session: COMPTABLE });
    const tableau = await screen.findByRole("table", { name: "Factures de la plateforme" });
    for (const attendu of ["balance", "-balance"]) {
      await user.click(within(tableau).getByRole("button", { name: /Reste dû/ }));
      await waitFor(() =>
        expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toBe(attendu),
      );
    }
  });
});
