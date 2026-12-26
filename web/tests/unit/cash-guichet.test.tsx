import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranGuichet } from "@/features/cash/guichet";
import type { FactureDue, Guichet, PaiementDetaille } from "@/features/cash/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

/** Sans pause entre les frappes : ces parcours en comptent beaucoup. */
const clavier = () => userEvent.setup({ delay: null });

const ALINE = { id: "e-1", matricule: "ELV-2026-00001", display_name: "Kabila Aline" };

const facture = (partiel: Partial<FactureDue>): FactureDue => ({
  id: "f-1",
  number: "FAC-2026-00001",
  label: "Minerval",
  currency: "USD",
  status: "issued",
  issue_date: "2026-09-10",
  due_date: "2027-01-15",
  next_due_date: "2026-11-01",
  total_minor: 10_000,
  paid_minor: 0,
  balance_minor: 10_000,
  overdue_minor: 5_000,
  ...partiel,
});

function guichet(partiel: Partial<Guichet> = {}, factures = [facture({})]): Guichet {
  return {
    base_currency: "USD",
    today: "2026-12-24",
    exchange_rate: {
      id: "t-1",
      from_currency: "USD",
      to_currency: "CDF",
      rate: "2500.00000000",
      effective_at: "2026-12-20T08:00:00Z",
    },
    methods: [
      { id: "m-esp", name: "Espèces", kind: "cash", requires_reference: false },
      { id: "m-mob", name: "Mobile money", kind: "mobile_money", requires_reference: true },
      { id: "m-chq", name: "Chèque", kind: "cheque", requires_reference: true },
    ],
    registers: [
      {
        id: "c-usd",
        name: "Guichet USD",
        currency: "USD",
        session: { id: "s-1", opened_at: "2026-12-24T07:00:00Z", mine: true },
      },
      {
        id: "c-cdf",
        name: "Guichet CDF",
        currency: "CDF",
        session: { id: "s-2", opened_at: "2026-12-24T07:00:00Z", mine: true },
      },
    ],
    situation: {
      student: ALINE,
      class: { id: "k-1", display_name: "1re Électronique A" },
      payers: ["Kabila Irène"],
      known_payers: [
        { type: "guardian", person_id: "pe-1", name: "Kabila Irène" },
        { type: "student", person_id: "pe-2", name: "Kabila Aline" },
      ],
      invoices: factures,
      credits: [],
    },
    ...partiel,
  };
}

const RECU = { id: "r-1", number: "REC-2026-00001" };
const paiement = {
  id: "p-1",
  number: "PAI-2026-00001",
  status: "validated",
  student: ALINE,
  amount_minor: 250_000,
  currency: "CDF",
  receipt: RECU,
  credit: null,
} as unknown as PaiementDetaille;

function ouvrir(donnees: Guichet, reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    "GET /finance/payments/counter": { corps: donnees },
    "GET /finance/receipts/r-1/pdf": () =>
      new Response("%PDF-1.7", {
        headers: {
          "Content-Type": "application/pdf",
          "Content-Disposition": 'inline; filename="recu-REC-2026-00001.pdf"',
        },
      }),
    ...reponses,
  });
  rendreEcran(<EcranGuichet />, {
    url: "/finances/paiements/nouveau?eleve=e-1",
    session: { permissions: ["payment.create", "payment.read", "student.read"] },
  });
  return appels;
}

const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([appel]) => appel).filter((a) => a.methode === "POST");

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: () => "blob:recu",
    revokeObjectURL: () => {},
  }));
});
afterEach(() => vi.unstubAllGlobals());

describe("guichet d'encaissement", () => {
  it("encaisse des francs sur une facture en dollars, au clavier, jusqu'au reçu", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "POST /finance/payments": { statut: 201, corps: paiement },
    });
    const montant = await screen.findByLabelText("Montant reçu");
    // L'élève vient de l'URL : la saisie commence par le montant.
    await waitFor(() => expect(montant).toHaveFocus());
    expect(screen.getByLabelText("Payé par")).toHaveTextContent("Kabila Irène (parent)");
    // Des espèces se comptent le jour même : aucune autre date à donner.
    expect(screen.queryByLabelText("Argent reçu le")).not.toBeInTheDocument();
    expect(screen.getByText(/En retard depuis le 01\/11\/2026/)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "CDF" }));
    await user.click(montant);
    await user.keyboard("250000");
    expect(
      screen.getByLabelText("Montant affecté à FAC-2026-00001"),
    ).toHaveValue("100,00");
    const recapitulatif = screen.getByRole("complementary", { name: "Récapitulatif" });
    expect(recapitulatif).toHaveTextContent("250 000 CDF");
    expect(recapitulatif).toHaveTextContent("soit 100,00 USD");
    expect(recapitulatif).toHaveTextContent("1 USD = 2 500 CDF");

    // Entrée dans le montant ouvre la confirmation, puis enregistre.
    await user.keyboard("{Enter}");
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("Kabila Aline, payé par Kabila Irène (Espèces).");
    expect(envois(appels)).toHaveLength(0);
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer le paiement" }),
    );

    expect(
      await screen.findByRole("heading", { name: "Paiement enregistré" }),
    ).toBeInTheDocument();
    expect(await screen.findByTitle("Reçu REC-2026-00001")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimer" })).toBeEnabled();
    const [envoi] = envois(appels);
    expect(envoi!.corps).toEqual({
      student_id: "e-1",
      amount_minor: 250_000,
      currency: "CDF",
      payment_method_id: "m-esp",
      cash_register_id: "c-cdf",
      reference: null,
      payer_type: "guardian",
      payer_person_id: "pe-1",
      payer_name: "Kabila Irène",
      received_on: null,
      exchange_rate_id: "t-1",
      allocations: [{ invoice_id: "f-1", amount_invoice_minor: 10_000 }],
      expected_credit_minor: 0,
    });
    expect(envoi!.entetes.get("Idempotency-Key")).toMatch(/.{8,}/);
  });

  it("propose du plus ancien au plus récent, puis accepte une autre affectation", async () => {
    const user = clavier();
    const appels = ouvrir(
      guichet({}, [
        facture({ id: "f-1", number: "FAC-1", balance_minor: 4_000 }),
        facture({ id: "f-2", number: "FAC-2", balance_minor: 6_000, overdue_minor: 0 }),
      ]),
      { "POST /finance/payments": { statut: 201, corps: paiement } },
    );
    await user.type(await screen.findByLabelText("Montant reçu"), "50");
    const premiere = screen.getByLabelText("Montant affecté à FAC-1");
    const seconde = screen.getByLabelText("Montant affecté à FAC-2");
    expect([premiere, seconde].map((c) => (c as HTMLInputElement).value)).toEqual([
      "40,00",
      "10,00",
    ]);

    await user.clear(premiere);
    await user.type(premiere, "15,50");
    expect(seconde).toHaveValue("10,00");
    expect(screen.getByRole("complementary")).toHaveTextContent(
      "Crédit de l'élève24,50 USD",
    );
    await user.click(screen.getByRole("button", { name: "Rétablir la proposition" }));
    expect(premiere).toHaveValue("40,00");

    await user.clear(premiere);
    await user.type(premiere, "40,01");
    expect(screen.getByText("Supérieur au solde.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Encaisser/ }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(envois(appels)).toHaveLength(0);
  });

  it("calcule le montant exact qui règle tout", async () => {
    const user = clavier();
    ouvrir(
      guichet({}, [
        facture({ id: "f-1", number: "FAC-1", balance_minor: 4_000 }),
        facture({ id: "f-2", number: "FAC-2", currency: "CDF", balance_minor: 50_000 }),
      ]),
    );
    await user.click(
      await screen.findByRole("button", { name: /Tout régler : 60,00/ }),
    );
    expect(screen.getByLabelText("Montant reçu")).toHaveValue("60,00");
    expect(screen.getByLabelText("Montant affecté à FAC-2")).toHaveValue("50000");
  });

  it("garde la saisie et relit les factures quand le solde a changé", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "POST /finance/payments": {
        statut: 409,
        corps: {
          code: "ALLOCATION_EXCEEDS_BALANCE",
          message: "Le montant affecté dépasse le solde de la facture FAC-2026-00001. Actualisez les factures.",
          details: [],
          request_id: "req_9",
        },
      },
    });
    await user.type(await screen.findByLabelText("Montant reçu"), "100{Enter}");
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer le paiement" }),
    );
    expect(await within(dialogue).findByRole("alert")).toHaveTextContent(
      "dépasse le solde",
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.filter(([a]) => a.chemin === "/finance/payments/counter")
          .length,
      ).toBeGreaterThan(1),
    );
    await user.click(within(dialogue).getByRole("button", { name: "Annuler" }));
    expect(screen.getByLabelText("Montant reçu")).toHaveValue("100");
  });

  it("propose la devise de la seule caisse ouverte", async () => {
    const [, caisseCdf] = guichet().registers;
    ouvrir(guichet({ registers: [caisseCdf!] }));
    expect(await screen.findByRole("radio", { name: "CDF" })).toBeChecked();
    expect(screen.queryByText(/n'est ouverte/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Tout régler : 250/ })).toBeInTheDocument();
  });

  it("explique pourquoi l'encaissement est impossible", async () => {
    const user = clavier();
    ouvrir(guichet({ registers: [], exchange_rate: null }));
    expect(
      await screen.findByText("Aucune caisse en USD n'est ouverte."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ouvrir une caisse" })).toHaveAttribute(
      "href",
      "/finances/caisse",
    );
    await user.click(screen.getByRole("radio", { name: "CDF" }));
    await user.type(screen.getByLabelText("Montant reçu"), "5000");
    expect(
      screen.getByText(/Aucun taux de change validé n'est en vigueur/),
    ).toBeInTheDocument();
  });

  it("exige la référence d'un paiement mobile", async () => {
    const user = clavier();
    const appels = ouvrir(guichet());
    await user.type(await screen.findByLabelText("Montant reçu"), "10");
    await user.click(screen.getByLabelText("Mode de paiement"));
    await user.click(await screen.findByRole("option", { name: "Mobile money" }));
    expect(screen.queryByLabelText("Caisse")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Encaisser/ }));
    expect(
      await screen.findByLabelText("Référence de l'opération"),
    ).toHaveAccessibleDescription("Indiquez la référence de l'opération.");
    expect(envois(appels)).toHaveLength(0);
  });

  async function confirmer(user: ReturnType<typeof clavier>) {
    await user.click(screen.getByRole("button", { name: /^Encaisser \d/ }));
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer le paiement" }),
    );
    return dialogue;
  }

  it("prend le nom d'une personne qui n'est pas au dossier de l'élève", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "POST /finance/payments": { statut: 201, corps: paiement },
    });
    await user.type(await screen.findByLabelText("Montant reçu"), "100");
    expect(screen.queryByLabelText("Nom de la personne qui paie")).not.toBeInTheDocument();
    await user.click(screen.getByLabelText("Payé par"));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Kabila Irène (parent)",
      "Kabila Aline (élève)",
      "Un employé de l'école",
      "Une autre personne",
    ]);
    await user.click(screen.getByRole("option", { name: "Une autre personne" }));
    await user.click(screen.getByRole("button", { name: /^Encaisser \d/ }));
    const nom = await screen.findByLabelText("Nom de la personne qui paie");
    expect(nom).toHaveAccessibleDescription("Indiquez le nom de la personne qui paie.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await user.type(nom, "Mwamba Joseph");
    const dialogue = await confirmer(user);
    expect(dialogue).toHaveTextContent("payé par Mwamba Joseph (Espèces)");
    await waitFor(() => expect(envois(appels)).toHaveLength(1));
    expect(envois(appels)[0]!.corps).toMatchObject({
      payer_type: "other",
      payer_person_id: null,
      payer_name: "Mwamba Joseph",
    });
  });

  it("convertit un virement arrivé la veille au taux de ce jour-là", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "GET /finance/payments/counter": ({ recherche }) => ({
        corps: guichet(
          recherche.get("received_on") === "2026-12-23"
            ? {
                exchange_rate: {
                  id: "t-0",
                  from_currency: "USD",
                  to_currency: "CDF",
                  rate: "2000.00000000",
                  effective_at: "2026-12-01T08:00:00Z",
                },
              }
            : {},
        ),
      }),
      "POST /finance/payments": { statut: 201, corps: paiement },
    });
    await user.click(await screen.findByRole("radio", { name: "CDF" }));
    await user.type(screen.getByLabelText("Montant reçu"), "200000");
    await user.click(screen.getByLabelText("Mode de paiement"));
    await user.click(await screen.findByRole("option", { name: "Mobile money" }));
    await user.type(screen.getByLabelText("Référence de l'opération"), "MM-77");
    const affecte = screen.getByLabelText("Montant affecté à FAC-2026-00001");
    expect(affecte).toHaveValue("80,00");
    const date = screen.getByLabelText("Argent reçu le");
    expect(date).toHaveValue("2026-12-24");
    await user.clear(date);
    await user.type(date, "2026-12-23");
    await waitFor(() => expect(affecte).toHaveValue("100,00"));
    expect(screen.getByRole("complementary")).toHaveTextContent("1 USD = 2 000 CDF");
    const dialogue = await confirmer(user);
    expect(dialogue).toHaveTextContent("Argent reçu le 23/12/2026.");
    await waitFor(() => expect(envois(appels)).toHaveLength(1));
    expect(envois(appels)[0]!.corps).toMatchObject({
      received_on: "2026-12-23",
      exchange_rate_id: "t-0",
      reference: "MM-77",
    });
  });

  it("refuse une date de réception de plus d'un an avant d'enregistrer", async () => {
    const user = clavier();
    const appels = ouvrir(guichet());
    await user.type(await screen.findByLabelText("Montant reçu"), "10");
    await user.click(screen.getByLabelText("Mode de paiement"));
    await user.click(await screen.findByRole("option", { name: "Mobile money" }));
    await user.type(screen.getByLabelText("Référence de l'opération"), "MM-78");
    const date = screen.getByLabelText("Argent reçu le");
    await user.clear(date);
    await user.type(date, "2025-12-22");
    await user.click(screen.getByRole("button", { name: /^Encaisser \d/ }));
    expect(
      await screen.findByText("Cette date a plus d'un an : vérifiez l'année."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(envois(appels)).toHaveLength(0);
  });

  it("dit pourquoi un parent retiré du dossier ne peut plus payer, et relit les payeurs", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "POST /finance/payments": {
        statut: 422,
        corps: {
          code: "PAYER_NOT_LINKED",
          message: "Cette personne n'est pas liée à cet élève. Choisissez qui paie dans la liste à jour.",
          details: [],
        },
      },
    });
    await user.type(await screen.findByLabelText("Montant reçu"), "100");
    const lectures = () =>
      appels.mock.calls.filter(([a]) => a.chemin === "/finance/payments/counter").length;
    const avant = lectures();
    const dialogue = await confirmer(user);
    expect(await within(dialogue).findByRole("alert")).toHaveTextContent("n'est pas liée");
    await waitFor(() => expect(lectures()).toBeGreaterThan(avant));
  });

  it("n'encaisse rien tant que le taux d'un autre jour n'est pas lu", async () => {
    const user = clavier();
    const appels = ouvrir(guichet(), {
      "GET /finance/payments/counter": ({ recherche }) =>
        recherche.has("received_on")
          ? { statut: 422, corps: { code: "VALIDATION_ERROR", message: "Refusé.", details: [] } }
          : { corps: guichet() },
    });
    await user.type(await screen.findByLabelText("Montant reçu"), "10");
    await user.click(screen.getByLabelText("Mode de paiement"));
    await user.click(await screen.findByRole("option", { name: "Chèque" }));
    expect(screen.getByLabelText("Numéro du chèque")).toBeInTheDocument();
    const date = screen.getByLabelText("Argent reçu le");
    await user.clear(date);
    await user.type(date, "2026-12-20");
    expect(
      await screen.findByText("Le taux du 20/12/2026 n'a pas pu être lu."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Encaisser \d/ })).toBeDisabled();
    expect(envois(appels)).toHaveLength(0);
  });
});
