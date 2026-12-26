/** Textes imprimés et accord de deux personnes (FR-FIN-021, FR-FIN-015). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ReglesFinances } from "@/features/finance/reglages";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const REGLES = {
  payment_terms: "Payable à la caisse, de 8 h à 12 h",
  bank_details: null,
  footer: null,
  expense_threshold_minor: null,
  base_currency: "USD",
  expense_managers: 3,
  version: 4,
};
const ouvrir = (regles: object, permissions: string[], reponses: ReponsesApi = {}) => {
  const appels = simulerApi({ "GET /finance/settings": { corps: regles }, ...reponses });
  rendreEcran(<ReglesFinances />, {
    url: "/configuration/finances?onglet=regles",
    session: { permissions },
  });
  return appels;
};
const ecritures = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([a]) => a).filter((a) => a.methode === "PUT");

afterEach(() => vi.unstubAllGlobals());

describe("règles financières de l'école", () => {
  it("enregistre les textes avec la version lue, et dit quand un collègue les a changés", async () => {
    const user = userEvent.setup();
    let conflit = true;
    const appels = ouvrir(REGLES, ["fee.manage"], {
      "PUT /finance/settings/mentions": () =>
        conflit
          ? {
              statut: 409,
              corps: {
                code: "VERSION_CONFLICT",
                message: "Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.",
                details: [],
              },
            }
          : { corps: { ...REGLES, version: 5 } },
    });
    expect(await screen.findByText("Payable à la caisse, de 8 h à 12 h")).toBeInTheDocument();
    expect(screen.getAllByText("Aucun texte")).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Modifier les textes" }));
    const panneau = await screen.findByRole("dialog");
    await user.type(within(panneau).getByLabelText(/^Coordonnées bancaires/), "Compte 00123");
    const enregistrer = within(panneau).getByRole("button", { name: "Enregistrer les textes" });
    await user.click(enregistrer);
    expect(await within(panneau).findByText(/a été modifié entre-temps/)).toBeInTheDocument();
    conflit = false;
    await user.click(enregistrer);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(ecritures(appels).at(-1)!.corps).toEqual({
      payment_terms: "Payable à la caisse, de 8 h à 12 h",
      bank_details: "Compte 00123",
      footer: "",
      version: 4,
    });
  });

  it("laisse la direction choisir le montant qui demande deux accords", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(REGLES, ["tenant.settings.update"], {
      "PUT /finance/settings/expense-approval": { corps: { ...REGLES, expense_threshold_minor: 50_000 } },
    });
    expect(await screen.findByText(/quel que soit son montant/)).toBeInTheDocument();
    // Les textes sont l'affaire de la comptabilité.
    expect(screen.queryByRole("button", { name: "Modifier les textes" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Modifier la règle des dépenses" }));
    const panneau = await screen.findByRole("dialog");
    expect(within(panneau).queryByLabelText("Montant")).not.toBeInTheDocument();
    await user.click(
      within(panneau).getByRole("switch", { name: /accord de deux personnes/ }),
    );
    const enregistrer = within(panneau).getByRole("button", { name: "Enregistrer la règle" });
    await user.click(enregistrer);
    expect(await within(panneau).findByText("Indiquez un montant valide.")).toBeInTheDocument();
    await user.type(within(panneau).getByLabelText("Montant"), "500");
    await user.click(enregistrer);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(ecritures(appels).at(-1)!.corps).toEqual({ threshold_minor: 50_000, version: 4 });
  });

  it("explique pourquoi la règle ne se choisit pas à deux", async () => {
    ouvrir({ ...REGLES, expense_managers: 2 }, ["tenant.settings.update"]);
    expect(await screen.findByText(/suppose trois personnes/)).toBeInTheDocument();
    expect(screen.getByText(/Votre école en a 2\./)).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Modifier la règle des dépenses" }),
    ).not.toBeInTheDocument();
  });

  it("se lit sans se modifier à la caisse", async () => {
    ouvrir({ ...REGLES, expense_threshold_minor: 50_000 }, ["payment.create"]);
    expect(await screen.findByText(/Au-delà de 500,00.USD/)).toBeInTheDocument();
    expect(screen.getByText("La direction de l'école choisit cette règle.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
