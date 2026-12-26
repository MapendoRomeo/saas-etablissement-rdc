/** Facturation en lot : aperçu obligatoire, émission, aperçu périmé (US-13-02). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranFacturation } from "@/features/finance/facturation";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const frais = (id: string, name: string, mandatory: boolean) => ({
  id,
  academic_year_id: "a-2026",
  code: id.toUpperCase(),
  name,
  fee_type: "tuition",
  amount_minor: 10_001,
  currency: "USD",
  mandatory,
  active: true,
  version: 1,
  applicabilities: [],
  installments: [],
});
const eleve = (id: string, nom: string, status: string, total?: number) => ({
  enrollment_id: `i-${id}`,
  student: { id, matricule: `M-${id}`, display_name: nom },
  class: { id: "c-1", display_name: "1re A" },
  status,
  invoices: total
    ? [
        {
          currency: "USD",
          subtotal_minor: 10_001,
          discount_minor: 10_001 - total,
          total_minor: total,
          due_date: "2027-02-22",
          lines: [{ fee_id: "f-1", description: "Minerval", total_minor: total }],
        },
      ]
    : [],
});
const TOTAUX = [{ currency: "USD", invoice_count: 2, total_minor: 15_001 }];
const APERCU = {
  scope_label: "1re A",
  student_count: 3,
  to_invoice_count: 2,
  up_to_date_count: 1,
  no_fee_count: 0,
  totals: TOTAUX,
  students: [
    eleve("1", "Kabila Aline", "to_invoice", 10_001),
    eleve("2", "Mbuyi Benoît", "to_invoice", 5_000),
    eleve("3", "Ilunga Chantal", "up_to_date"),
  ],
};
const LECTURES: ReponsesApi = {
  "GET /finance/fees": {
    corps: { items: [frais("f-1", "Minerval", true), frais("f-2", "Transport", false)] },
  },
  "GET /academics/classes": {
    corps: { items: [{ id: "c-1", display_name: "1re A" }] },
  },
  "GET /academics/structure": { corps: { levels: [], sections: [] } },
  "POST /finance/invoices/batch/preview": { corps: APERCU },
};
const SESSION = {
  permissions: ["invoice.create", "invoice.update", "academic.class.read"],
};

async function choisirClasse(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("combobox", { name: "Classe" }));
  await user.click(await screen.findByRole("option", { name: /1re A/ }));
}

afterEach(() => vi.unstubAllGlobals());

describe("facturation des frais", () => {
  it("exige une cible, puis n'écrit rien avant l'aperçu", async () => {
    const user = userEvent.setup();
    const appels = simulerApi(LECTURES);
    rendreEcran(<EcranFacturation />, {
      url: "/finances/factures/facturer",
      session: SESSION,
    });
    // Seuls les frais obligatoires sont proposés d'office.
    expect(await screen.findByRole("checkbox", { name: /Minerval/ })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Transport/ })).not.toBeChecked();
    expect(screen.queryByRole("button", { name: /Émettre/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    expect(
      screen.getByText("Choisissez qui facturer avant de voir l'aperçu."),
    ).toBeInTheDocument();
    expect(appels.mock.calls.some(([a]) => a.methode === "POST")).toBe(false);

    await choisirClasse(user);
    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    const tableau = await screen.findByRole("table", {
      name: "Aperçu de la facturation par élève",
    });
    expect(within(tableau).getAllByText("À facturer")).toHaveLength(2);
    expect(within(tableau).getByText("Déjà facturé")).toBeInTheDocument();
    expect(within(tableau).getByText(/remise de 50,01.USD/)).toBeInTheDocument();
    const [envoi] = appels.mock.calls.filter(([a]) => a.methode === "POST");
    expect(envoi![0].corps).toEqual({
      year_id: "a-2026",
      class_id: "c-1",
      fee_ids: ["f-1"],
    });
  });

  it("émet exactement l'aperçu accepté, avec une clé d'idempotence", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /finance/invoices/batch": {
        statut: 201,
        corps: { ...APERCU, created_count: 2, issued: true, invoices: [] },
      },
    });
    rendreEcran(<EcranFacturation />, {
      url: "/finances/factures/facturer",
      session: SESSION,
    });
    await choisirClasse(user);
    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    await user.click(await screen.findByRole("button", { name: "Émettre 2 factures" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(within(dialogue).getByText(/150,01.USD/)).toBeInTheDocument();
    expect(dialogue).toHaveTextContent("une erreur se corrige par un avoir");
    await user.click(within(dialogue).getByRole("button", { name: "Émettre 2 factures" }));
    await waitFor(() =>
      expect(window.location.pathname + window.location.search).toBe(
        "/finances/factures?class_id=c-1",
      ),
    );
    const envoi = appels.mock.calls.find(
      ([a]) => a.chemin === "/finance/invoices/batch",
    )![0];
    expect(envoi.corps).toMatchObject({ issue: true, expected_totals: TOTAUX });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("garde des brouillons, sans confirmation ni avis aux familles", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /finance/invoices/batch": {
        statut: 201,
        corps: { ...APERCU, created_count: 2, issued: false, invoices: [{ id: "x-1", number: null }, { id: "x-2", number: null }] },
      },
    });
    rendreEcran(<EcranFacturation />, {
      url: "/finances/factures/facturer",
      session: SESSION,
    });
    await choisirClasse(user);
    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    await user.click(await screen.findByRole("button", { name: "Garder en brouillon" }));
    // La liste s'ouvre sur eux : c'est de là qu'ils s'émettent.
    await waitFor(() =>
      expect(window.location.pathname + window.location.search).toBe(
        "/finances/factures?status=draft&class_id=c-1",
      ),
    );
    const envoi = appels.mock.calls.find(
      ([a]) => a.chemin === "/finance/invoices/batch",
    )![0];
    expect(envoi.corps).toMatchObject({ issue: false, expected_totals: TOTAUX });
  });

  it("dit pourquoi des brouillons n'ont pas pu être gardés", async () => {
    const user = userEvent.setup();
    simulerApi({
      ...LECTURES,
      "POST /finance/invoices/batch": {
        statut: 409,
        corps: { code: "YEAR_CLOSED", message: "Cette année scolaire est clôturée.", details: [] },
      },
    });
    rendreEcran(<EcranFacturation />, { url: "/finances/factures/facturer", session: SESSION });
    await choisirClasse(user);
    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    await user.click(await screen.findByRole("button", { name: "Garder en brouillon" }));
    expect(await screen.findByText("Cette année scolaire est clôturée.")).toBeInTheDocument();
  });

  it("ferme la confirmation et relance l'aperçu s'il est périmé", async () => {
    const user = userEvent.setup();
    simulerApi({
      ...LECTURES,
      "POST /finance/invoices/batch": {
        statut: 409,
        corps: {
          code: "PREVIEW_STALE",
          message: "Les frais ont changé depuis l'aperçu.",
          details: [],
        },
      },
    });
    rendreEcran(<EcranFacturation />, {
      url: "/finances/factures/facturer",
      session: SESSION,
    });
    await choisirClasse(user);
    await user.click(screen.getByRole("button", { name: "Voir l'aperçu" }));
    await user.click(await screen.findByRole("button", { name: "Émettre 2 factures" }));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", {
        name: "Émettre 2 factures",
      }),
    );
    expect(
      await screen.findByText("Les frais ont changé depuis l'aperçu."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Relancer l'aperçu" }));
    expect(
      await screen.findByRole("button", { name: "Émettre 2 factures" }),
    ).toBeInTheDocument();
  });

  it("explique quoi faire sans grille de frais, et refuse sans permission", async () => {
    simulerApi({ ...LECTURES, "GET /finance/fees": { corps: { items: [] } } });
    const { unmount } = rendreEcran(<EcranFacturation />, { session: SESSION });
    expect(await screen.findByRole("link", { name: "Définir les frais" })).toHaveAttribute(
      "href",
      "/configuration/finances",
    );
    unmount();
    simulerApi(LECTURES);
    rendreEcran(<EcranFacturation />, { session: { permissions: ["invoice.read"] } });
    expect(await screen.findByText("Facturation indisponible")).toBeInTheDocument();
  });
});
