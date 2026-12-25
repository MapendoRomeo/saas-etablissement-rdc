/** Avoir d'une facture émise : l'établir, le lire, garder des sommes justes (US-13-02, US-13-07). */

import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FicheFacture } from "@/features/finance/fiche-facture";
import { EcranFactures } from "@/features/finance/liste-factures";
import type { Avoir, FactureDetaillee } from "@/features/finance/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { routeur } from "../aide/navigation";

/** 120,00 USD facturés, 40,00 payés : 80,00 restent dus. */
const FACTURE: FactureDetaillee = {
  id: "x-1",
  number: "FAC-2026-00001",
  student: { id: "e-1", matricule: "ELV-2026-00001", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re A" },
  year: { id: "a-2026", name: "2026-2027" },
  issue_date: "2026-10-01",
  due_date: "2027-02-22",
  next_due_date: "2027-02-22",
  currency: "USD",
  subtotal_minor: 12_000,
  discount_minor: 0,
  total_minor: 12_000,
  credited_minor: 0,
  paid_minor: 4_000,
  balance_minor: 8_000,
  overdue_minor: 0,
  overdue: false,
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
      unit_amount_minor: 12_000,
      discount_minor: 0,
      total_minor: 12_000,
      due_date: "2027-02-22",
      discounts: [],
    },
  ],
  installments: [],
  payments: [],
  credit_notes: [],
  issued_by: { user_id: "u-9", label: "Grâce Kalala" },
};
const AVOIR: Avoir = {
  id: "av-1",
  number: "AV-2026-00001",
  amount_minor: 3_000,
  released_minor: 0,
  reason: "Tarif d'une autre classe",
  issued_at: "2026-11-05T10:00:00Z",
  issued_by: { user_id: "u-9", label: "Grâce Kalala" },
};
const CREDITEE: FactureDetaillee = {
  ...FACTURE,
  credited_minor: 3_000,
  balance_minor: 5_000,
  credit_notes: [AVOIR],
  version: 4,
};
const COMPTABLE = { permissions: ["invoice.read", "invoice.void"] };
const ENVOI = "/finance/invoices/x-1/credit-notes";

const refus = (statut: number, code: string, message = "Refusé.") => ({
  statut,
  corps: { code, message, details: [] },
});

function ouvrirFiche(session: { permissions: string[] } = COMPTABLE) {
  rendreEcran(<FicheFacture id="x-1" />, { url: "/finances/factures/x-1", session });
}

async function ouvrirMenu(user: ReturnType<typeof userEvent.setup>) {
  await user.click(
    await screen.findByRole("button", { name: "Autres actions sur la facture" }),
  );
}

async function ouvrirDialogue(user: ReturnType<typeof userEvent.setup>) {
  await ouvrirMenu(user);
  await user.click(await screen.findByRole("menuitem", { name: "Établir un avoir" }));
  return screen.findByRole("dialog", { name: "Établir un avoir" });
}

const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([appel]) => appel).filter((appel) => appel.chemin === ENVOI);

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => "blob:pdf");
  URL.revokeObjectURL = vi.fn();
  // jsdom n'ouvre pas les liens de téléchargement.
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("établir un avoir", () => {
  it("dit l'effet avant de valider, puis confirme l'identité et envoie une seule écriture", async () => {
    const user = userEvent.setup();
    let confirme = false;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: confirme ? CREDITEE : FACTURE }),
      [`POST ${ENVOI}`]: () =>
        confirme ? { statut: 201, corps: CREDITEE } : refus(401, "STEP_UP_REQUIRED"),
      "POST /api/auth/step-up": () => {
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    const effet = within(dialogue).getByRole("status");
    const montant = within(dialogue).getByLabelText("Montant de l'avoir");
    // Tout ce qui peut encore être crédité est proposé, sans erreur avant la saisie.
    expect(montant).toHaveValue("120,00");
    expect(montant).toHaveAccessibleDescription(/Au plus 120,00.USD/);
    await user.clear(montant);
    expect(effet).toHaveTextContent(/^Le solde est de 80,00.USD\.$/);
    await user.type(montant, "30");
    expect(effet).toHaveTextContent(/^Le solde passera de 80,00 à 50,00.USD\.$/);
    // Au-delà du solde, l'excédent a déjà été payé : il revient à l'élève.
    await user.clear(montant);
    await user.type(montant, "100");
    expect(effet).toHaveTextContent(
      /^Le solde passera de 80,00 à 0,00.USD\. 20,00.USD déjà payés deviendront un crédit pour l'élève\.$/,
    );
    await user.clear(montant);
    await user.type(montant, "30");
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    await user.click(within(dialogue).getByRole("button", { name: "Établir l'avoir" }));

    const identite = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.type(within(identite).getByLabelText(/Mot de passe/), "mot-de-passe-de-test{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(envois(appels)).toHaveLength(2);
    const envoi = envois(appels)[1]!;
    expect(envoi.corps).toEqual({
      amount_minor: 3_000,
      reason: "Tarif d'une autre classe",
      version: 3,
    });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
    const etape = appels.mock.calls.find(([a]) => a.chemin === "/api/auth/step-up")![0];
    expect(etape.corps).toMatchObject({ action: "credit_note.issue" });
    expect(await screen.findByRole("table", { name: "Avoirs de la facture" })).toBeInTheDocument();
  });

  it("refuse un avoir plus grand que ce qui reste à créditer, sans appeler l'API", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ "GET /finance/invoices/x-1": { corps: CREDITEE } });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    const montant = within(dialogue).getByLabelText("Montant de l'avoir");
    expect(montant).toHaveValue("90,00");
    await user.clear(montant);
    await user.type(montant, "90,01");
    expect(within(dialogue).getByRole("status")).toHaveTextContent(/^Le solde est de 50,00.USD\.$/);
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    await user.click(within(dialogue).getByRole("button", { name: "Établir l'avoir" }));
    expect(
      await within(dialogue).findAllByText(/Au plus 90,00.USD : 30,00.USD d'avoirs ont déjà été établis\./),
    ).not.toHaveLength(0);
    expect(envois(appels)).toHaveLength(0);
  });

  it("annonce le crédit de l'élève quand la facture est déjà payée", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: { ...FACTURE, status: "paid", paid_minor: 12_000, balance_minor: 0 },
      },
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    const effet = within(dialogue).getByRole("status");
    const montant = within(dialogue).getByLabelText("Montant de l'avoir");
    await user.clear(montant);
    expect(effet).toHaveTextContent("Cette facture est déjà réglée.");
    await user.type(montant, "20");
    expect(effet).toHaveTextContent(
      /^20,00.USD déjà payés deviendront un crédit pour l'élève\.$/,
    );
  });

  it("dit que le crédit suit la devise du paiement quand elle diffère de la facture", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: {
          ...FACTURE,
          payments: [
            {
              payment_id: "p-1",
              number: "PAI-2026-00001",
              paid_at: "2026-10-05T10:00:00Z",
              method: "Espèces",
              amount_invoice_minor: 4_000,
              amount_payment_minor: 11_400_000,
              currency: "CDF",
              exchange_rate: "2850",
              reversed_at: null,
            },
          ],
        },
      },
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    expect(within(dialogue).getByRole("status")).toHaveTextContent(
      /40,00.USD déjà payés deviendront un crédit pour l'élève, dans la devise du paiement\.$/,
    );
  });

  it("met la fiche à jour quand un collègue a annulé la facture entre-temps", async () => {
    const user = userEvent.setup();
    let actuelle = FACTURE;
    simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: actuelle }),
      [`POST ${ENVOI}`]: () =>
        refus(409, "INVOICE_NOT_ISSUED", "Cette facture est annulée."),
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    actuelle = { ...FACTURE, status: "void", version: 4 };
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    await user.click(within(dialogue).getByRole("button", { name: "Établir l'avoir" }));
    expect(await within(dialogue).findByText("Cette facture est annulée.")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect((await screen.findAllByText("Annulée"))[0]).toBeInTheDocument();
  });

  it("relit la facture modifiée entre-temps, puis renvoie avec sa nouvelle version", async () => {
    const user = userEvent.setup();
    let actuelle = FACTURE;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: actuelle }),
      [`POST ${ENVOI}`]: ({ corps }) => {
        if ((corps as { version: number }).version === actuelle.version) {
          return { statut: 201, corps: actuelle };
        }
        return refus(409, "VERSION_CONFLICT", "Version périmée.");
      },
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    // Un encaissement passe au guichet pendant la saisie.
    actuelle = { ...FACTURE, paid_minor: 10_000, balance_minor: 2_000, version: 5 };
    const montant = within(dialogue).getByLabelText("Montant de l'avoir");
    await user.clear(montant);
    await user.type(montant, "30");
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    const valider = within(dialogue).getByRole("button", { name: "Établir l'avoir" });
    await user.click(valider);
    expect(
      await within(dialogue).findByText(/La facture a changé pendant votre saisie/),
    ).toBeInTheDocument();
    // L'effet annoncé suit la facture relue ; la saisie est gardée.
    expect(within(dialogue).getByRole("status")).toHaveTextContent(
      /Le solde passera de 20,00 à 0,00.USD\. 10,00.USD déjà payés deviendront un crédit/,
    );
    await user.click(valider);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(envois(appels).map((a) => (a.corps as { version: number }).version)).toEqual([3, 5]);
  });

  it("n'établit pas un second avoir quand la réponse du premier s'est perdue", async () => {
    const user = userEvent.setup();
    let actuelle = FACTURE;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: actuelle }),
      [`POST ${ENVOI}`]: () => {
        if (actuelle === CREDITEE) return { statut: 201, corps: CREDITEE };
        // L'avoir est enregistré, mais la connexion tombe avant la réponse.
        actuelle = CREDITEE;
        throw new TypeError("Failed to fetch");
      },
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    const montant = within(dialogue).getByLabelText("Montant de l'avoir");
    await user.clear(montant);
    await user.type(montant, "30");
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    const valider = within(dialogue).getByRole("button", { name: "Établir l'avoir" });
    await user.click(valider);
    expect(
      await within(dialogue).findByText(/La connexion est interrompue/),
    ).toBeInTheDocument();
    // Le réseau revient : la fiche se relit toute seule, derrière le dialogue.
    act(() => {
      window.dispatchEvent(new Event("offline"));
      window.dispatchEvent(new Event("online"));
    });
    expect(
      await screen.findByRole("table", { name: "Avoirs de la facture", hidden: true }),
    ).toBeInTheDocument();
    expect(within(dialogue).getByRole("status")).toHaveTextContent(/de 80,00 à 50,00.USD/);
    await user.click(valider);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    // Même clé et même corps : l'API reconnaît l'envoi et rend le premier avoir.
    const [premier, second] = envois(appels);
    expect(second!.corps).toEqual(premier!.corps);
    expect(second!.entetes.get("Idempotency-Key")).toBe(
      premier!.entetes.get("Idempotency-Key"),
    );
  });

  it("reste ouvert et dit pourquoi quand la facture n'a plus rien à créditer", async () => {
    const user = userEvent.setup();
    let actuelle: FactureDetaillee = FACTURE;
    const appels = simulerApi({
      "GET /finance/invoices/x-1": () => ({ corps: actuelle }),
      [`POST ${ENVOI}`]: () => refus(409, "VERSION_CONFLICT", "Version périmée."),
    });
    ouvrirFiche();
    const dialogue = await ouvrirDialogue(user);
    // Un collègue crédite toute la facture pendant la saisie.
    actuelle = {
      ...CREDITEE,
      status: "paid",
      credited_minor: 12_000,
      paid_minor: 0,
      balance_minor: 0,
    };
    await user.type(within(dialogue).getByLabelText("Motif"), "Tarif d'une autre classe");
    const valider = within(dialogue).getByRole("button", { name: "Établir l'avoir" });
    await user.click(valider);
    expect(
      await within(dialogue).findByText(/La facture a changé pendant votre saisie/),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Établir un avoir" })).toBeInTheDocument();
    await user.click(valider);
    expect(
      await within(dialogue).findAllByText(/Au plus 0,00.USD : 120,00.USD d'avoirs ont déjà été établis\./),
    ).not.toHaveLength(0);
    expect(envois(appels)).toHaveLength(1);
  });
});

describe("refaire une facture soldée par avoir", () => {
  const SOLDEE: FactureDetaillee = {
    ...CREDITEE,
    status: "paid",
    credited_minor: 12_000,
    paid_minor: 0,
    balance_minor: 0,
  };
  const COMPTABLE_COMPLET = { permissions: [...COMPTABLE.permissions, "invoice.create"] };

  it("prépare un brouillon des mêmes frais et l'ouvre", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/invoices/x-1": { corps: SOLDEE },
      "POST /finance/invoices/x-1/rebill": {
        statut: 201,
        corps: { ...FACTURE, id: "x-2", number: null, status: "draft" },
      },
    });
    ouvrirFiche(COMPTABLE_COMPLET);
    await ouvrirMenu(user);
    await user.click(await screen.findByRole("menuitem", { name: "Facturer de nouveau" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("au tarif d'aujourd'hui");
    await user.click(within(dialogue).getByRole("button", { name: "Préparer la facture" }));
    await waitFor(() => expect(routeur.push).toHaveBeenCalledWith("/finances/factures/x-2"));
    const envoi = appels.mock.calls.find(([a]) => a.chemin.endsWith("/rebill"))![0];
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("n'est pas proposé tant que l'avoir ne couvre pas toute la facture", async () => {
    const user = userEvent.setup();
    simulerApi({ "GET /finance/invoices/x-1": { corps: CREDITEE } });
    ouvrirFiche(COMPTABLE_COMPLET);
    await ouvrirMenu(user);
    expect(await screen.findByRole("menuitem", { name: "Établir un avoir" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Facturer de nouveau" })).not.toBeInTheDocument();
  });
});

describe("facture qui porte un avoir", () => {
  it("liste ses avoirs, garde des sommes justes et ne s'annule plus", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/invoices/x-1": {
        corps: {
          ...CREDITEE,
          credit_notes: [{ ...AVOIR, amount_minor: 3_000, released_minor: 1_000 }],
        },
      },
      "GET /finance/credit-notes/av-1/pdf": () =>
        new Response("%PDF-1.7", { headers: { "Content-Type": "application/pdf" } }),
    });
    ouvrirFiche();
    const avoirs = await screen.findByRole("table", { name: "Avoirs de la facture" });
    expect(avoirs).toHaveTextContent("AV-2026-00001");
    expect(avoirs).toHaveTextContent("Tarif d'une autre classe");
    expect(avoirs).toHaveTextContent("05/11/2026");
    expect(avoirs).toHaveTextContent("Grâce Kalala");
    expect(avoirs).toHaveTextContent(/30,00.USDdont 10,00.USD en crédit/);

    // 120,00 − 30,00 − 40,00 = 50,00.
    const reste = screen.getByRole("region", { name: "Reste à payer" });
    expect(reste).toHaveTextContent(/50,00.USD/);
    expect(reste).toHaveTextContent(/Déjà réglé : 40,00.USD/);
    expect(reste).toHaveTextContent(/Avoirs : −30,00.USD/);
    expect(reste).toHaveTextContent(/Total : 120,00.USD/);

    await user.click(
      screen.getAllByRole("button", { name: "Télécharger l'avoir AV-2026-00001" })[0]!,
    );
    await waitFor(() =>
      expect(appels.mock.calls.map(([a]) => a.chemin)).toContain(
        "/finance/credit-notes/av-1/pdf",
      ),
    );

    await ouvrirMenu(user);
    expect(await screen.findByRole("menuitem", { name: "Établir un avoir" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Annuler la facture" })).not.toBeInTheDocument();
  });

  it("se lit « Soldée par avoir » quand les avoirs couvrent tout", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: {
          ...CREDITEE,
          status: "paid",
          credited_minor: 12_000,
          paid_minor: 0,
          balance_minor: 0,
        },
      },
    });
    ouvrirFiche();
    expect(await screen.findByText("Soldée par avoir")).toBeInTheDocument();
    expect(screen.queryByText("Payée")).not.toBeInTheDocument();
    // Une barre vide laisserait croire que tout reste dû.
    const reste = screen.getByRole("region", { name: "Reste à payer" });
    expect(within(reste).queryByRole("img")).not.toBeInTheDocument();
    await ouvrirMenu(user);
    await screen.findByRole("menuitem", { name: "Voir les factures de l'élève" });
    expect(screen.queryByRole("menuitem", { name: "Établir un avoir" })).not.toBeInTheDocument();
  });

  it("ne dit pas réglée une échéance que l'avoir a couverte", async () => {
    const tranche = {
      label: "Première tranche",
      due_date: "2027-01-15",
      amount_minor: 3_000,
      overdue: false,
    };
    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: {
          ...CREDITEE,
          status: "issued",
          paid_minor: 0,
          balance_minor: 9_000,
          installments: [
            { ...tranche, sequence: 1, paid_minor: 3_000 },
            { ...tranche, sequence: 2, label: "Solde", amount_minor: 9_000, paid_minor: 0 },
          ],
        } satisfies FactureDetaillee,
      },
    });
    ouvrirFiche();
    const echeances = await screen.findByRole("table", { name: "Échéances de la facture" });
    const couverte = within(echeances).getAllByRole("row")[1]!;
    expect(couverte).toHaveTextContent("Soldée");
    expect(couverte).not.toHaveTextContent("Réglée");
    expect(within(couverte).getByRole("img")).toHaveAccessibleName(
      /30,00.USD couverts sur 30,00.USD/,
    );
  });

  it("ne propose rien sans la permission, ni sur un brouillon", async () => {
    const user = userEvent.setup();
    simulerApi({ "GET /finance/invoices/x-1": { corps: FACTURE } });
    const { unmount } = rendreEcran(<FicheFacture id="x-1" />, {
      session: { permissions: ["invoice.read"] },
    });
    await ouvrirMenu(user);
    await screen.findByRole("menuitem", { name: "Voir les factures de l'élève" });
    expect(screen.queryByRole("menuitem", { name: "Établir un avoir" })).not.toBeInTheDocument();
    unmount();

    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: { ...FACTURE, number: null, status: "draft", paid_minor: 0, balance_minor: 12_000 },
      },
    });
    ouvrirFiche();
    await ouvrirMenu(user);
    expect(await screen.findByRole("menuitem", { name: "Annuler la facture" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Établir un avoir" })).not.toBeInTheDocument();
  });

  it("montre l'avoir dans la liste seulement s'il existe", async () => {
    const { lines, installments, payments, credit_notes, issued_by, ...ligne } = CREDITEE;
    void [lines, installments, payments, credit_notes, issued_by];
    simulerApi({
      "GET /academics/classes": { corps: { items: [] } },
      "GET /finance/invoices": {
        corps: {
          items: [
            ligne,
            {
              ...ligne,
              id: "x-2",
              number: "FAC-2026-00002",
              status: "paid",
              credited_minor: 12_000,
              paid_minor: 0,
              balance_minor: 0,
            },
            {
              ...ligne,
              id: "x-3",
              number: "FAC-2026-00003",
              status: "paid",
              credited_minor: 0,
              paid_minor: 12_000,
              balance_minor: 0,
            },
          ],
          page: 1,
          page_size: 25,
          total: 3,
          totals: [],
        },
      },
    });
    rendreEcran(<EcranFactures />, { url: "/finances/factures", session: COMPTABLE });
    const tableau = await screen.findByRole("table", { name: "Factures de l'année" });
    const [, creditee, soldee, payee] = within(tableau).getAllByRole("row");
    expect(creditee).toHaveTextContent(/120,00.USDavoir −30,00.USD.*50,00.USD/);
    expect(soldee).toHaveTextContent("Soldée par avoir");
    expect(payee).toHaveTextContent("Payée");
    expect(payee).not.toHaveTextContent("avoir");
  });
});
