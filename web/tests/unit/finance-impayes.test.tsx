/** Impayés : filtres, export, rappels groupés ; brouillons émis ensemble (UX-FIN-10). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranFactures } from "@/features/finance/liste-factures";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const solde = (id: string, nom: string, retard: number, partiel: object = {}) => ({
  student: { id, matricule: `M-${id}`, display_name: nom },
  class: { id: "c-1", display_name: "1re A" },
  level: "secondaire",
  oldest_due_date: retard > 0 ? "2026-11-15" : null,
  last_reminder_at: null,
  currency_totals: [
    { currency: "USD", invoiced_minor: 10_000, paid_minor: 0, balance_minor: 10_000, overdue_minor: retard },
  ],
  ...partiel,
});
const SOLDES = {
  items: [
    solde("e-1", "Kabila Aline", 6_000),
    solde("e-2", "Mbuyi Benoît", 6_000, { last_reminder_at: "2026-12-01T08:00:00Z" }),
    solde("e-3", "Ilunga Chantal", 0),
  ],
  page: 1,
  page_size: 25,
  total: 3,
  totals: [{ currency: "USD", balance_minor: 30_000, overdue_minor: 12_000 }],
};
const LECTURES: ReponsesApi = {
  "GET /academics/classes": { corps: { items: [{ id: "c-1", display_name: "1re A" }] } },
  "GET /finance/balances": { corps: SOLDES },
};
const COMPTABLE = {
  permissions: ["invoice.read", "invoice.update", "report.export", "academic.class.read"],
};
const ouvrir = (reponses: ReponsesApi, session: object = COMPTABLE, url = "?vue=soldes") => {
  const appels = simulerApi({ ...LECTURES, ...reponses });
  rendreEcran(<EcranFactures />, { url: `/finances/factures${url}`, session });
  return appels;
};
const derniere = (appels: ReturnType<typeof simulerApi>, chemin: string) =>
  appels.mock.calls.map(([a]) => a).filter((a) => a.chemin === chemin).at(-1)!;

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x", revokeObjectURL: () => {} }));
});
afterEach(() => vi.unstubAllGlobals());

describe("impayés", () => {
  it("se filtrent par niveau et par période, se trient et se totalisent", async () => {
    const user = userEvent.setup();
    const appels = ouvrir({});
    const tableau = await screen.findByRole("table", { name: "Élèves dont un solde reste à payer" });
    expect(screen.getByText(/Reste à encaisser/)).toHaveTextContent(/300,00.USD, dont 120,00.USD en retard/);
    expect(within(tableau).getByText("01/12/2026")).toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: "Niveau" }));
    await user.click(await screen.findByRole("option", { name: "Secondaire" }));
    await user.type(screen.getByLabelText("Échéances du"), "2026-11-01");
    await waitFor(() => {
      const { recherche } = derniere(appels, "/finance/balances");
      expect([recherche.get("level"), recherche.get("from")]).toEqual(["secondaire", "2026-11-01"]);
    });
    await user.click(within(tableau).getByRole("button", { name: /Élève/ }));
    await waitFor(() =>
      expect(derniere(appels, "/finance/balances").recherche.get("sort")).toBe("student"),
    );
  });

  it("s'exportent avec les filtres de l'écran", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      {
        "GET /finance/balances/export": () =>
          new Response("PK", {
            headers: { "Content-Disposition": 'attachment; filename="impayes-2026-12-26.xlsx"' },
          }),
      },
      COMPTABLE,
      "?vue=soldes&level=secondaire&overdue=true&sort=-class",
    );
    await screen.findByRole("table", { name: "Élèves dont un solde reste à payer" });
    await user.click(screen.getByRole("button", { name: "Exporter" }));
    await user.click(await screen.findByRole("menuitem", { name: "Pour Excel" }));
    await waitFor(() => expect(derniere(appels, "/finance/balances/export")).toBeDefined());
    const { recherche } = derniere(appels, "/finance/balances/export");
    expect(Object.fromEntries(recherche)).toEqual({
      year_id: "a-2026",
      level: "secondaire",
      overdue: "true",
      sort: "-class",
      format: "xlsx",
    });
  });

  it("se relancent à plusieurs, et disent à qui rien n'est parti", async () => {
    const user = userEvent.setup();
    const appels = ouvrir({
      "POST /finance/invoices/reminders": {
        corps: {
          reminded_invoices: 1,
          reminded_students: 1,
          accounts: 1,
          skipped: [
            {
              invoice: { id: "x-2", number: "FAC-2" },
              student: { id: "e-2", display_name: "Mbuyi Benoît" },
              reason: "no_account",
            },
          ],
        },
      },
    });
    // Rien n'est en retard pour Chantal : elle ne se choisit pas.
    await screen.findAllByRole("checkbox", { name: "Choisir Kabila Aline" });
    expect(screen.queryByRole("checkbox", { name: "Choisir Ilunga Chantal" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relancer" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Choisir toute la page" }));
    expect(screen.getByText("2 élèves choisis")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Relancer" }));
    const dialogue = await screen.findByRole("alertdialog", { name: "Relancer les familles de 2 élèves ?" });
    await user.click(within(dialogue).getByRole("button", { name: "Envoyer le rappel" }));
    expect(await screen.findByText("Rappel envoyé pour 1 élève.")).toBeInTheDocument();
    expect(
      screen.getByText("Mbuyi Benoît, facture FAC-2 : aucun parent n'a de compte, appelez la famille."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/choisis/)).not.toBeInTheDocument();
    expect(derniere(appels, "/finance/invoices/reminders").corps).toEqual({
      year_id: "a-2026",
      student_ids: ["e-1", "e-2"],
    });
  });

  it("se lisent sans relancer ni exporter avec un rôle de lecture", async () => {
    ouvrir({}, { permissions: ["invoice.read"] });
    await screen.findByRole("table", { name: "Élèves dont un solde reste à payer" });
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Exporter" })).not.toBeInTheDocument();
  });
});

describe("brouillons de factures", () => {
  const facture = (id: string, nom: string, status: string) => ({
    id,
    number: status === "draft" ? null : `FAC-${id}`,
    student: { id: `e-${id}`, matricule: `M-${id}`, display_name: nom },
    class: { id: "c-1", display_name: "1re A" },
    year: { id: "a-2026", name: "2026-2027", status: "active" },
    next_due_date: null,
    due_date: "2027-01-10",
    currency: "USD",
    total_minor: 10_000,
    paid_minor: 0,
    credited_minor: 0,
    balance_minor: 10_000,
    overdue_minor: 0,
    overdue: false,
    status,
  });
  const FACTURES = {
    items: [facture("1", "Kabila Aline", "draft"), facture("2", "Mbuyi Benoît", "issued")],
    page: 1,
    page_size: 25,
    total: 2,
    totals: [],
  };

  it("s'émettent ensemble depuis la liste, après confirmation", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(
      {
        "GET /finance/invoices": { corps: FACTURES },
        "POST /finance/invoices/batch/issue": { corps: { issued_count: 1, invoices: [] } },
      },
      COMPTABLE,
      "",
    );
    await user.click(
      (await screen.findAllByRole("checkbox", { name: "Choisir le brouillon de Kabila Aline" }))[0]!,
    );
    expect(screen.queryByRole("checkbox", { name: /Benoît/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Émettre 1 facture" }));
    const dialogue = await screen.findByRole("alertdialog", { name: "Émettre 1 facture ?" });
    expect(dialogue).toHaveTextContent("une erreur se corrige par un avoir");
    await user.click(within(dialogue).getByRole("button", { name: "Émettre 1 facture" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(derniere(appels, "/finance/invoices/batch/issue").corps).toEqual({ invoice_ids: ["1"] });
    expect(screen.queryByText(/brouillon choisi/)).not.toBeInTheDocument();
  });

  it("ne se choisissent pas sans le droit d'émettre", async () => {
    ouvrir({ "GET /finance/invoices": { corps: FACTURES } }, { permissions: ["invoice.read"] }, "");
    await screen.findByRole("table", { name: "Factures de l'année" });
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });
});
