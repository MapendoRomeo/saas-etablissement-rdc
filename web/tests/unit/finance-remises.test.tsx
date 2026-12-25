/** Remises : demande et décision par une autre personne (US-13-06). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranRemises } from "@/features/finance/remises";
import { rendreEcran, simulerApi } from "../aide/ecran";

const remise = (partiel: object) => ({
  id: "d-1",
  student: { id: "e-1", matricule: "M-1", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re A" },
  fee: null,
  discount_type: "percentage",
  percentage: "50.00",
  amount_minor: null,
  currency: null,
  remaining_minor: null,
  applied: [],
  reason: "Enfant du personnel",
  status: "pending",
  requested_by: { user_id: "u-9", label: "Grâce Kalala" },
  decided_by: null,
  decided_at: null,
  created_at: "2026-12-20T08:00:00Z",
  ...partiel,
});
const page = (items: object[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length, pending_count: 1 },
});
const SESSION = { permissions: ["invoice.read", "fee.manage", "fee.read", "student.read"] };

afterEach(() => vi.unstubAllGlobals());

describe("remises", () => {
  it("laisse décider une autre personne, jamais le demandeur", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/discounts": page([
        remise({}),
        remise({ id: "d-2", requested_by: { user_id: "u-1", label: "Moi" } }),
        remise({
          id: "d-3",
          status: "approved",
          discount_type: "fixed",
          amount_minor: 5_000,
          currency: "USD",
          remaining_minor: 2_555,
          percentage: null,
        }),
      ]),
      "POST /finance/discounts/d-1/approve": { corps: remise({ status: "approved" }) },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: SESSION });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    expect(within(tableau).getAllByRole("button", { name: /^Approuver la remise de/ })).toHaveLength(1);
    expect(within(tableau).getByText("par une autre personne")).toBeInTheDocument();
    expect(within(tableau).getByText(/Reste 25,55.USD/)).toBeInTheDocument();

    await user.click(within(tableau).getByRole("button", { name: /^Approuver la remise de/ }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("50 % pour Kabila Aline, sur tous les frais de l'année");
    await user.click(within(dialogue).getByRole("button", { name: "Approuver la remise" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.some(([a]) => a.chemin === "/finance/discounts/d-1/approve")).toBe(true);
  });

  it("envoie une remise fixe en unité mineure, après contrôle de la saisie", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/discounts": page([]),
      "GET /finance/fees": { corps: { items: [] } },
      "GET /students": {
        corps: { items: [{ id: "e-1", matricule: "M-1", display_name: "Kabila Aline" }], total: 1 },
      },
      "POST /finance/discounts": { statut: 201, corps: remise({}) },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: SESSION });
    await user.click((await screen.findAllByRole("button", { name: "Demander une remise" }))[0]!);
    const panneau = await screen.findByRole("dialog", { name: "Demander une remise" });
    await user.click(within(panneau).getByRole("button", { name: "Demander la remise" }));
    expect(await within(panneau).findByText("3 champs sont à corriger.")).toBeInTheDocument();

    await user.click(within(panneau).getByRole("combobox", { name: "Élève" }));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    await user.click(within(panneau).getByRole("radio", { name: "Montant fixe" }));
    await user.type(within(panneau).getByLabelText("Montant pour l'année"), "50,25");
    await user.type(within(panneau).getByLabelText("Motif"), "Orphelin de père");
    await user.click(within(panneau).getByRole("button", { name: "Demander la remise" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.find(([a]) => a.methode === "POST")![0].corps).toEqual({
      year_id: "a-2026",
      student_id: "e-1",
      fee_id: null,
      discount_type: "fixed",
      amount_minor: 5_025,
      currency: "USD",
      reason: "Orphelin de père",
    });
  });
});
