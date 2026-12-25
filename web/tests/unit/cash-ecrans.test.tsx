import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranCaisse } from "@/features/cash/caisse";
import { ConfigurationCaisse } from "@/features/cash/configuration-caisse";
import { EcranDepenses } from "@/features/cash/depenses";
import { FichePaiement } from "@/features/cash/fiche-paiement";
import { EcranPaiements } from "@/features/cash/journal";
import type {
  Caisse,
  Depense,
  PaiementDetaille,
  SessionCaisse,
} from "@/features/cash/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { documentRecu } from "./documents-jeu";

afterEach(() => vi.unstubAllGlobals());

const page = (items: unknown[], extra: object = {}) => ({
  corps: { items, page: 1, page_size: 25, total: items.length, ...extra },
});
const envoi = (appels: ReturnType<typeof simulerApi>, chemin: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode !== "GET" && appel.chemin === chemin);

const PAIEMENT: PaiementDetaille = {
  id: "p-1",
  number: "PAI-2026-00001",
  status: "validated",
  paid_at: "2026-12-24T09:00:00Z",
  student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
  class: { id: "k-1", display_name: "1re Électronique A" },
  payer_name: "Irène Kabila",
  amount_minor: 100_000,
  currency: "CDF",
  base_amount_minor: 3_512,
  base_currency: "USD",
  method: { id: "m-1", name: "Espèces", kind: "cash" },
  reference: null,
  cashier: { user_id: "u-2", label: "Grâce Kalala" },
  receipt: { id: "r-1", number: "REC-2026-00001" },
  refunded_minor: 0,
  cash_register: { id: "c-1", name: "Guichet CDF" },
  cash_session: { id: "s-1", status: "open" },
  exchange_rate: {
    id: "t-1",
    from_currency: "USD",
    to_currency: "CDF",
    rate: "2847.55000000",
    effective_at: "2026-12-20T08:00:00Z",
  },
  reversed_at: null,
  reversal_reason: null,
  reversed_by: null,
  allocations: [
    {
      id: "a-1",
      invoice: { id: "f-1", number: "FAC-2026-00001" },
      invoice_currency: "USD",
      amount_invoice_minor: 3_512,
      amount_payment_minor: 100_000,
      amount_base_minor: 3_512,
      created_at: "2026-12-24T09:00:00Z",
    },
  ],
  credit: null,
  refunds: [],
  refundable_minor: 100_000,
  reversible: true,
};

describe("journal des paiements", () => {
  it("affiche les encaissements, leurs totaux par devise et relie la fiche", async () => {
    const total = (currency: string, status: string, amount_minor: number) => ({
      currency,
      status,
      amount_minor,
      count: 1,
      method: PAIEMENT.method,
    });
    const appels = simulerApi({
      "GET /finance/payments": page([PAIEMENT], {
        totals: [
          total("CDF", "validated", 100_000),
          total("USD", "validated", 5_000),
          total("USD", "reversed", 9_900),
        ],
      }),
      "GET /finance/payment-methods": { corps: { items: [] } },
    });
    rendreEcran(<EcranPaiements />, {
      url: "/finances/paiements?from=2026-12-24",
      session: { permissions: ["payment.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Journal des paiements" });
    expect(
      within(tableau).getByRole("link", { name: "Kabila Aline" }),
    ).toHaveAttribute("href", "/finances/paiements/p-1");
    expect(screen.getByText(/100 000 CDF et 50,00 USD/)).toBeInTheDocument();
    const lecture = appels.mock.calls.find(([a]) => a.chemin === "/finance/payments")!;
    expect(lecture[0].recherche.get("from")).toBe("2026-12-24");
    expect(
      screen.queryByRole("link", { name: "Encaisser un paiement" }),
    ).not.toBeInTheDocument();
  });
});

describe("fiche d'un paiement", () => {
  /** Une annulation que l'API refuse tant que l'identité n'est pas confirmée. */
  function annulationProtegee() {
    let confirme = false;
    const appels = simulerApi({
      "GET /finance/payments/p-1": { corps: PAIEMENT },
      "POST /finance/payments/p-1/reverse": () =>
        confirme
          ? { corps: { ...PAIEMENT, status: "reversed" } }
          : {
              statut: 401,
              corps: {
                code: "STEP_UP_REQUIRED",
                message: "Une réauthentification récente est requise pour cette action.",
                details: [],
              },
            },
      "POST /api/auth/step-up": ({ corps }) => {
        if ((corps as { password?: string }).password !== "mot-de-passe-de-test") {
          return {
            statut: 401,
            corps: { code: "STEP_UP_FAILED", message: "Refusé.", details: [] },
          };
        }
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    rendreEcran(<FichePaiement id="p-1" />, {
      url: "/finances/paiements/p-1",
      session: { permissions: ["payment.read", "payment.update"] },
    });
    return appels;
  }

  it("annule après un motif, puis une confirmation d'identité demandée par l'API", async () => {
    const user = userEvent.setup();
    const appels = annulationProtegee();
    expect(await screen.findByText("35,12 USD", { selector: "dd" })).toBeInTheDocument();
    expect(screen.getByText(/1 USD = 2 847,55 CDF/)).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Actions pour PAI-2026-00001" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Annuler le paiement" }));
    const dialogue = await screen.findByRole("dialog", { name: "Annuler ce paiement" });
    await user.click(within(dialogue).getByRole("button", { name: "Annuler le paiement" }));
    expect(
      await within(dialogue).findByLabelText("Motif de l'annulation"),
    ).toHaveAccessibleDescription(/5 caractères au moins/);
    await user.type(
      within(dialogue).getByLabelText("Motif de l'annulation"),
      "Montant saisi deux fois",
    );
    await user.click(within(dialogue).getByRole("button", { name: "Annuler le paiement" }));

    const identite = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(identite).getByLabelText(/Mot de passe/),
      "mot-de-passe-de-test{Enter}",
    );
    await waitFor(() =>
      expect(envoi(appels, "/finance/payments/p-1/reverse")).toHaveLength(2),
    );
    expect(envoi(appels, "/finance/payments/p-1/reverse")[1]!.corps).toEqual({
      reason: "Montant saisi deux fois",
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("n'annule rien si l'identité est refusée ou la confirmation abandonnée", async () => {
    const user = userEvent.setup();
    const appels = annulationProtegee();
    await user.click(
      await screen.findByRole("button", { name: "Actions pour PAI-2026-00001" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Annuler le paiement" }));
    const dialogue = await screen.findByRole("dialog", { name: "Annuler ce paiement" });
    await user.type(
      within(dialogue).getByLabelText("Motif de l'annulation"),
      "Montant saisi deux fois",
    );
    await user.click(within(dialogue).getByRole("button", { name: "Annuler le paiement" }));
    const identite = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(within(identite).getByLabelText(/Mot de passe/), "erreur{Enter}");
    expect(
      await within(identite).findByText("Réauthentification refusée."),
    ).toBeInTheDocument();
    expect(envoi(appels, "/finance/payments/p-1/reverse")).toHaveLength(1);

    await user.click(within(identite).getByRole("button", { name: "Annuler" }));
    expect(
      await within(dialogue).findByText(
        "Votre identité n'a pas été confirmée : rien n'a été enregistré.",
      ),
    ).toBeInTheDocument();
    expect(within(dialogue).getByLabelText("Motif de l'annulation")).toHaveValue(
      "Montant saisi deux fois",
    );
    expect(envoi(appels, "/finance/payments/p-1/reverse")).toHaveLength(1);
  });

  it("montre ses pièces à l'équipe et n'en laisse joindre qu'à qui encaisse", async () => {
    const appels = simulerApi({
      "GET /finance/payments/p-1": { corps: PAIEMENT },
      "GET /documents": page([documentRecu({ title: "Bordereau" })]),
    });
    const lecture = ["payment.read", "document.read", "document.upload"];
    const afficher = (permissions: string[]) =>
      rendreEcran(<FichePaiement id="p-1" />, {
        url: "/finances/paiements/p-1",
        session: { permissions },
      });
    const { unmount } = afficher([...lecture, "payment.create"]);
    expect(
      await screen.findByRole("button", { name: "Télécharger Bordereau" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Ajouter un document" }),
    ).toBeInTheDocument();
    const { recherche } = appels.mock.calls.find(
      ([a]) => a.chemin === "/documents",
    )![0];
    expect([recherche.get("owner_type"), recherche.get("owner_id")]).toEqual([
      "payment",
      "p-1",
    ]);
    unmount();

    afficher(lecture);
    expect(
      await screen.findByRole("button", { name: "Télécharger Bordereau" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un document" }),
    ).not.toBeInTheDocument();
  });

  it("ne parle pas des pièces internes à un parent, même s'il enseigne ici", async () => {
    // L'API ne donne à une famille que le nom du caissier, pas son compte.
    const cashier = { label: "Grâce Kalala" } as PaiementDetaille["cashier"];
    const appels = simulerApi({
      "GET /finance/payments/p-1": { corps: { ...PAIEMENT, cashier } },
    });
    rendreEcran(<FichePaiement id="p-1" />, {
      url: "/finances/paiements/p-1",
      session: {
        permissions: ["payment.read", "document.read", "document.upload"],
      },
    });
    expect(await screen.findByText("Grâce Kalala")).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Pièces" }),
    ).not.toBeInTheDocument();
    expect(appels.mock.calls.some(([a]) => a.chemin === "/documents")).toBe(
      false,
    );
  });

  it("oriente vers un remboursement quand la caisse est clôturée", async () => {
    simulerApi({
      "GET /finance/payments/p-1": {
        corps: {
          ...PAIEMENT,
          reversible: false,
          cash_session: { id: "s-1", status: "closed" },
        },
      },
    });
    rendreEcran(<FichePaiement id="p-1" />, {
      url: "/finances/paiements/p-1",
      session: { permissions: ["payment.read", "payment.update"] },
    });
    expect(
      await screen.findByText(/une correction passe par un remboursement/),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /^Actions pour/ }),
    ).not.toBeInTheDocument();
  });
});

const CAISSE: Caisse = {
  id: "c-1",
  code: "GUICHET_USD",
  name: "Guichet USD",
  currency: "USD",
  campus: null,
  active: true,
  used: true,
  cashiers: [],
  can_open: true,
  open_session: null,
  last_closing_balance_minor: 2_000,
  version: 3,
};
const SESSION: SessionCaisse = {
  id: "s-1",
  status: "open",
  currency: "USD",
  register: { id: "c-1", code: "GUICHET_USD", name: "Guichet USD" },
  cashier: { user_id: "u-1", label: "Grâce Kalala" },
  opened_at: new Date().toISOString(),
  closed_at: null,
  closed_by: null,
  opening_balance_minor: 2_000,
  cash_payments_minor: 6_000,
  cash_refunds_minor: 0,
  cash_expenses_minor: 0,
  cash_expense_returns_minor: 0,
  expected_balance_minor: 8_000,
  closing_balance_minor: null,
  difference_minor: null,
  notes: null,
  by_method: [
    { method: { id: "m-1", name: "Espèces", kind: "cash" }, count: 2, amount_minor: 6_000 },
  ],
  reversed_count: 0,
};

describe("caisse", () => {
  it("montre l'écart en direct et exige son explication avant la clôture", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/cash-registers": { corps: { items: [CAISSE] } },
      "GET /finance/cash-sessions/current": { corps: { items: [SESSION] } },
      "GET /finance/cash-sessions": page([]),
      "POST /finance/cash-sessions/s-1/close": { corps: { ...SESSION, status: "closed" } },
    });
    rendreEcran(<EcranCaisse />, {
      url: "/finances/caisse",
      session: { permissions: ["payment.create"] },
    });
    await user.click(await screen.findByRole("button", { name: "Clôturer la caisse" }));
    const feuille = await screen.findByRole("dialog");
    await user.type(within(feuille).getByLabelText("Montant compté"), "75");
    expect(within(feuille).getByText(/Écart : −5,00.USD/)).toBeInTheDocument();
    await user.click(within(feuille).getByRole("button", { name: "Clôturer la caisse" }));
    expect(
      await within(feuille).findByLabelText("Explication de l'écart"),
    ).toHaveAccessibleDescription(/Expliquez l'écart/);
    expect(envoi(appels, "/finance/cash-sessions/s-1/close")).toHaveLength(0);

    await user.type(
      within(feuille).getByLabelText("Explication de l'écart"),
      "Billet refusé",
    );
    await user.click(within(feuille).getByRole("button", { name: "Clôturer la caisse" }));
    await waitFor(() =>
      expect(envoi(appels, "/finance/cash-sessions/s-1/close")[0]?.corps).toEqual({
        closing_balance_minor: 7_500,
        notes: "Billet refusé",
      }),
    );
  });

  it("propose la dernière clôture à l'ouverture ; la direction consulte sans agir", async () => {
    const reponses = {
      "GET /finance/cash-registers": { corps: { items: [CAISSE] } },
      "GET /finance/cash-sessions/current": { corps: { items: [] } },
      "GET /finance/cash-sessions": page([]),
    };
    const user = userEvent.setup();
    simulerApi(reponses);
    const { unmount } = rendreEcran(<EcranCaisse />, {
      url: "/finances/caisse",
      session: { permissions: ["payment.create"] },
    });
    await user.click(await screen.findByRole("button", { name: "Ouvrir la caisse" }));
    expect(
      within(await screen.findByRole("dialog")).getByLabelText("Fonds de caisse compté"),
    ).toHaveValue("20,00");
    unmount();

    simulerApi({
      ...reponses,
      "GET /finance/cash-registers": {
        corps: { items: [{ ...CAISSE, can_open: false }] },
      },
    });
    rendreEcran(<EcranCaisse />, {
      url: "/finances/caisse",
      session: { permissions: ["expense.read"] },
    });
    expect(await screen.findByRole("heading", { name: "Guichet USD" })).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ouvrir la caisse" }),
    ).not.toBeInTheDocument();
  });
});

const DEPENSE: Depense = {
  id: "d-1",
  number: "DEP-2026-00001",
  status: "submitted",
  version: 2,
  category: { id: "g-1", name: "Entretien" },
  vendor: "Quincaillerie du Lac",
  description: "Réparation du toit",
  amount_minor: 4_000,
  currency: "USD",
  base_amount_minor: 4_000,
  base_currency: "USD",
  exchange_rate: null,
  expense_date: "2026-12-01",
  created_at: "2026-12-01T08:00:00Z",
  created_by: { user_id: "u-9", label: "Henri Ngoy" },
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
const CATEGORIES = {
  corps: {
    items: [{ id: "g-1", code: "ENTRETIEN", name: "Entretien", active: true, used: true }],
  },
};

describe("dépenses", () => {
  const gerer = { permissions: ["expense.read", "expense.manage"] };

  it("réserve la décision à une autre personne que l'auteur", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/expenses": page([DEPENSE], { totals: [] }),
      "GET /finance/expense-categories": CATEGORIES,
      "POST /finance/expenses/d-1/approve": { corps: { ...DEPENSE, status: "approved" } },
    });
    const { unmount } = rendreEcran(<EcranDepenses />, {
      url: "/finances/depenses",
      session: gerer,
    });
    await user.click(
      (await screen.findAllByRole("button", { name: "Réparation du toit" }))[0]!,
    );
    await user.click(await screen.findByRole("button", { name: /Approuver 40,00/ }));
    await waitFor(() =>
      expect(envoi(appels, "/finance/expenses/d-1/approve")).toHaveLength(1),
    );
    unmount();

    // La pièce comptable se lit et se joint depuis la dépense.
    simulerApi({
      "GET /finance/expenses": page([DEPENSE], { totals: [] }),
      "GET /finance/expense-categories": CATEGORIES,
      "GET /documents": page([]),
    });
    const lecture = rendreEcran(<EcranDepenses />, {
      url: "/finances/depenses",
      session: { permissions: [...gerer.permissions, "document.read", "document.upload"] },
    });
    await user.click(
      (await screen.findAllByRole("button", { name: "Réparation du toit" }))[0]!,
    );
    expect(await screen.findByRole("heading", { name: "Pièces" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ajouter un document" })).toBeInTheDocument();
    lecture.unmount();

    simulerApi({
      "GET /finance/expenses": page(
        [{ ...DEPENSE, created_by: { user_id: "u-1", label: "Moi" } }],
        { totals: [] },
      ),
      "GET /finance/expense-categories": CATEGORIES,
    });
    rendreEcran(<EcranDepenses />, { url: "/finances/depenses", session: gerer });
    await user.click(
      (await screen.findAllByRole("button", { name: "Réparation du toit" }))[0]!,
    );
    expect(
      await screen.findByText("Une autre personne doit approuver cette dépense."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Approuver/ })).not.toBeInTheDocument();
  });

  it("convertit une dépense en francs et la soumet, ou la garde en brouillon", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/expenses": page([], { totals: [] }),
      "GET /finance/expense-categories": CATEGORIES,
      "GET /finance/exchange-rates/current": {
        corps: {
          id: "t-1",
          from_currency: "USD",
          to_currency: "CDF",
          rate: "2500.00000000",
          effective_at: "2026-12-20T08:00:00Z",
        },
      },
      "POST /finance/expenses": { statut: 201, corps: { ...DEPENSE, status: "draft" } },
    });
    rendreEcran(<EcranDepenses />, { url: "/finances/depenses", session: gerer });
    await user.click(
      (await screen.findAllByRole("button", { name: "Saisir une dépense" }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", { name: "Saisir une dépense" });
    await user.type(await within(feuille).findByLabelText("Objet"), "Carburant du bus");
    await user.click(within(feuille).getByRole("radio", { name: "CDF" }));
    await user.type(within(feuille).getByLabelText("Montant"), "250 000");
    expect(await within(feuille).findByText(/Soit 100,00.USD/)).toBeInTheDocument();
    await user.click(within(feuille).getByLabelText("Catégorie"));
    await user.click(await screen.findByRole("option", { name: "Entretien" }));
    await user.click(within(feuille).getByRole("button", { name: "Garder en brouillon" }));
    await waitFor(() => expect(envoi(appels, "/finance/expenses")).toHaveLength(1));
    expect(envoi(appels, "/finance/expenses")[0]!.corps).toMatchObject({
      description: "Carburant du bus",
      amount_minor: 250_000,
      currency: "CDF",
      category_id: "g-1",
      vendor: null,
      exchange_rate_id: "t-1",
      submit: false,
    });
  });
});

describe("configuration de l'encaissement", () => {
  it("crée un mode et protège la nature d'un mode déjà utilisé", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/payment-methods": {
        corps: {
          items: [
            {
              id: "m-1",
              code: "ESPECES",
              name: "Espèces",
              kind: "cash",
              requires_reference: false,
              active: true,
              used: true,
              version: 1,
            },
          ],
        },
      },
      "GET /finance/cash-registers": { corps: { items: [CAISSE] } },
      "PUT /finance/payment-methods/m-1": { corps: {} },
    });
    rendreEcran(<ConfigurationCaisse />, {
      url: "/configuration/finances",
      session: { permissions: ["fee.manage"] },
    });
    await user.click((await screen.findAllByRole("button", { name: "Modifier Espèces" }))[0]!);
    const feuille = await screen.findByRole("dialog", { name: "Modifier « Espèces »" });
    expect(within(feuille).getByLabelText("Type")).toBeDisabled();
    await user.clear(within(feuille).getByLabelText("Nom"));
    await user.type(within(feuille).getByLabelText("Nom"), "Argent liquide");
    await user.click(within(feuille).getByRole("button", { name: "Enregistrer le mode" }));
    await waitFor(() =>
      expect(envoi(appels, "/finance/payment-methods/m-1")[0]?.corps).toEqual({
        name: "Argent liquide",
        kind: "cash",
        requires_reference: false,
        active: true,
        version: 1,
      }),
    );
  });
});
