/** Synthèse des finances : à traiter, restes dus et opérations récentes. */

import { screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranSynthese } from "@/features/finance/synthese";
import { rendreEcran, simulerApi } from "../aide/ecran";

const SYNTHESE = {
  date: "2026-12-24",
  currency_totals: [
    { currency: "USD", invoiced_minor: 50_000, paid_minor: 10_000, balance_minor: 40_000, overdue_minor: 6_000, open_invoices: 4, overdue_invoices: 1 },
    { currency: "CDF", invoiced_minor: 20_000, paid_minor: 5_000, balance_minor: 15_000, overdue_minor: 0, open_invoices: 1, overdue_invoices: 0 },
  ],
  overdue_students: 1,
  current_rate: null,
  pending: { draft_invoices: 2, pending_discounts: 1, draft_rates: 0 },
  recent: [
    { kind: "invoice_issued", id: "x-1", number: "FAC-2026-00001", count: 4, student_name: null, class_name: "1re A", amount_minor: 40_000, currency: "USD", occurred_at: "2026-12-24T09:00:00Z", actor: { user_id: "u-9", label: "Grâce Kalala" } },
    { kind: "invoice_voided", id: "x-5", number: "FAC-2026-00005", count: 1, student_name: "Mbuyi Benoît", class_name: "1re A", amount_minor: 10_000, currency: "USD", occurred_at: "2026-12-23T09:00:00Z", actor: null },
  ],
};
const COMPTABLE = {
  permissions: [
    "invoice.read",
    "invoice.create",
    "invoice.update",
    "fee.read",
    "fee.manage",
    "exchange_rate.manage",
  ],
};

afterEach(() => vi.unstubAllGlobals());

describe("synthèse des finances", () => {
  it("met en tête ce qui attend une action, avec un lien vers chaque écran", async () => {
    simulerApi({ "GET /finance/balances/overview": { corps: SYNTHESE } });
    rendreEcran(<EcranSynthese />, { url: "/finances", session: COMPTABLE });
    const taches = within(await screen.findByRole("region", { name: "À traiter" }));
    expect(taches.getByRole("link", { name: "Saisir le taux de change" })).toHaveAttribute("href", "/finances/taux");
    expect(taches.getByRole("link", { name: "Décider 1 remise" })).toHaveAttribute(
      "href",
      "/finances/remises?status=pending",
    );
    expect(taches.getByRole("link", { name: "Émettre 2 factures en brouillon" })).toBeInTheDocument();
    expect(taches.getByText("1 élève avec une échéance dépassée.")).toBeInTheDocument();

    // Une devise par aplat : ni addition, ni mélange.
    const dollars = screen.getByRole("region", { name: "Reste à encaisser en dollars" });
    expect(dollars).toHaveTextContent(/400,00.USD.*100,00.USD encaissés, soit 20,0.%/);
    expect(dollars).not.toHaveTextContent("CDF");
    expect(within(dollars).getByRole("link", { name: "4 factures ouvertes" })).toHaveAttribute(
      "href",
      "/finances/factures",
    );
    expect(within(dollars).getByRole("link", { name: /60,00.USD en retard/ })).toHaveAttribute(
      "href",
      "/finances/factures?overdue=true",
    );
    const francs = screen.getByRole("region", { name: "Reste à encaisser en francs" });
    expect(francs).toHaveTextContent(/15.000.CDF.*1 facture ouverte/);
    expect(francs).not.toHaveTextContent("USD");
    expect(within(francs).queryByText(/en retard/)).not.toBeInTheDocument();
    const operations = screen.getByRole("table", { name: "Dernières opérations" });
    expect(within(operations).getByRole("link", { name: "4 factures émises" })).toHaveAttribute(
      "href",
      "/finances/factures",
    );
    expect(within(operations).getByRole("link", { name: "Facture FAC-2026-00005 annulée" })).toBeInTheDocument();
  });

  it("retire les avoirs de ce qui reste à encaisser, et le dit", async () => {
    const [dollars, francs] = SYNTHESE.currency_totals;
    simulerApi({
      "GET /finance/balances/overview": {
        corps: {
          ...SYNTHESE,
          currency_totals: [
            // 500,00 facturés, 100,00 d'avoirs, 100,00 encaissés : 300,00 restent dus.
            { ...dollars, credited_minor: 10_000, balance_minor: 30_000 },
            { ...francs, credited_minor: 0 },
          ],
        },
      },
    });
    rendreEcran(<EcranSynthese />, { url: "/finances", session: COMPTABLE });
    const enDollars = await screen.findByRole("region", { name: "Reste à encaisser en dollars" });
    expect(enDollars).toHaveTextContent(/300,00.USD.*100,00.USD encaissés, soit 25,0.%/);
    expect(enDollars).toHaveTextContent(/500,00.USD facturés, moins 100,00.USD d'avoirs/);
    expect(within(enDollars).getByRole("img")).toHaveAccessibleName(
      /100,00.USD encaissés sur 500,00.USD facturés, moins 100,00.USD d'avoirs/,
    );
    expect(screen.getByRole("region", { name: "Reste à encaisser en francs" })).not.toHaveTextContent(
      "avoirs",
    );
  });

  it("ne propose à la direction que ce qu'elle peut traiter", async () => {
    simulerApi({ "GET /finance/balances/overview": { corps: SYNTHESE } });
    rendreEcran(<EcranSynthese />, {
      url: "/finances",
      session: { permissions: ["invoice.read", "fee.read"] },
    });
    const taches = within(await screen.findByRole("region", { name: "À traiter" }));
    expect(
      taches.getAllByRole("link").map((lien) => lien.textContent),
    ).toEqual(["Voir les retards de paiement"]);
  });

  it("guide un établissement qui n'a encore rien facturé", async () => {
    simulerApi({
      "GET /finance/balances/overview": {
        corps: {
          ...SYNTHESE,
          currency_totals: [],
          overdue_students: 0,
          recent: [],
          pending: { draft_invoices: 0, pending_discounts: 0, draft_rates: 0 },
        },
      },
    });
    rendreEcran(<EcranSynthese />, { url: "/finances", session: { permissions: ["invoice.read", "fee.read"] } });
    expect(await screen.findByText("Aucune facture n'est encore émise cette année.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "À traiter" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Facturer des frais" })).not.toBeInTheDocument();
  });
});
