/** Taux de change : saisie, garde-fou d'écart, validation (US-13-10). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranTaux } from "@/features/finance/taux-change";
import { libellePermission } from "@/features/roles/permissions-lisibles";
import { rendreEcran, simulerApi } from "../aide/ecran";

const taux = (partiel: object) => ({
  id: "t-1",
  from_currency: "USD",
  to_currency: "CDF",
  rate: "2850.50000000",
  effective_at: "2026-12-20T08:00:00Z",
  source: "Banque centrale",
  status: "locked",
  is_current: true,
  entered_by: { user_id: "u-1", label: "Grâce Kalala" },
  validated_by: { user_id: "u-1", label: "Grâce Kalala" },
  validated_at: "2026-12-20T09:00:00Z",
  version: 3,
  ...partiel,
});
const EN_VIGUEUR = taux({});
const SAISI = taux({ id: "t-2", rate: "2900.00000000", status: "draft", is_current: false, validated_by: null });
const LECTURES = {
  "GET /finance/exchange-rates/current": { corps: EN_VIGUEUR },
  "GET /finance/exchange-rates": {
    corps: { items: [SAISI, EN_VIGUEUR], page: 1, page_size: 25, total: 2 },
  },
};
const GERANT = { permissions: ["fee.read", "exchange_rate.manage"] };

afterEach(() => vi.unstubAllGlobals());

describe("taux de change", () => {
  it("affiche le taux en vigueur et ce qui reste à valider", async () => {
    simulerApi(LECTURES);
    rendreEcran(<EcranTaux />, { url: "/finances/taux", session: GERANT });
    expect(await screen.findByText("En vigueur : 1 USD = 2 850,5 CDF")).toBeInTheDocument();
    const tableau = await screen.findByRole("table", { name: "Historique des taux de change" });
    expect(within(tableau).getByText("À valider")).toBeInTheDocument();
    expect(within(tableau).getByText("En vigueur")).toBeInTheDocument();
    // Seul le brouillon se corrige ou se valide.
    expect(within(tableau).getAllByRole("button", { name: /^Valider le taux du/ })).toHaveLength(1);
  });

  it("dit d'où vient le taux, qui s'en charge et comment il arrondit", async () => {
    simulerApi(LECTURES);
    rendreEcran(<EcranTaux />, { url: "/finances/taux", session: GERANT });
    const regle = await screen.findByRole("region", { name: "Comment le taux s'applique" });
    expect(regle).toHaveTextContent("Votre école le saisit, puis le valide.");
    // Le droit porte ici le nom que l'écran des rôles lui donne.
    const droit = libellePermission("exchange_rate.manage")!.toLowerCase();
    expect(regle).toHaveTextContent(`« ${droit} »`);
    expect(regle).toHaveTextContent("au centime en dollars, au franc en francs");
  });

  it("signale un écart inhabituel puis envoie un instant de Kinshasa", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /finance/exchange-rates": { statut: 201, corps: SAISI },
    });
    rendreEcran(<EcranTaux />, { url: "/finances/taux", session: GERANT });
    await user.click(await screen.findByRole("button", { name: "Saisir un taux" }));
    const panneau = await screen.findByRole("dialog");
    const champ = within(panneau).getByLabelText("Francs congolais pour 1 dollar");
    await user.type(champ, "28505");
    expect(within(panneau).getByText("Écart inhabituel")).toBeInTheDocument();
    await user.clear(champ);
    await user.type(champ, "2 860,25");
    expect(within(panneau).queryByText("Écart inhabituel")).not.toBeInTheDocument();
    const jour = within(panneau).getByLabelText("Date d'effet");
    await user.clear(jour);
    await user.type(jour, "2026-12-26");
    const heure = within(panneau).getByLabelText("Heure");
    await user.clear(heure);
    await user.type(heure, "07:30");
    await user.type(within(panneau).getByLabelText("Source"), "Bureau de change");
    await user.click(within(panneau).getByRole("button", { name: "Enregistrer le taux" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      from_currency: "USD",
      to_currency: "CDF",
      rate: "2860.25",
      effective_at: "2026-12-26T07:30:00+01:00",
      source: "Bureau de change",
    });
  });

  it("renvoie la version lue quand un taux saisi se corrige", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "PUT /finance/exchange-rates/t-2": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.",
          details: [],
        },
      },
    });
    rendreEcran(<EcranTaux />, { url: "/finances/taux", session: GERANT });
    await user.click((await screen.findAllByRole("button", { name: /^Corriger le taux/ }))[0]!);
    const panneau = await screen.findByRole("dialog");
    await user.click(within(panneau).getByRole("button", { name: "Enregistrer le taux" }));
    expect(await within(panneau).findByText(/a été modifié entre-temps/)).toBeInTheDocument();
    expect(appels.mock.calls.find(([a]) => a.methode === "PUT")![0].corps).toMatchObject({
      version: 3,
    });
  });

  it("valide après confirmation, et reste en lecture seule sans permission", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /finance/exchange-rates/t-2/validate": { corps: { ...SAISI, status: "validated", is_current: true } },
    });
    const { unmount } = rendreEcran(<EcranTaux />, { url: "/finances/taux", session: GERANT });
    const tableau = await screen.findByRole("table", { name: "Historique des taux de change" });
    await user.click(within(tableau).getByRole("button", { name: /^Valider le taux du/ }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(within(dialogue).getByText("1 USD = 2 900 CDF")).toBeInTheDocument();
    await user.click(within(dialogue).getByRole("button", { name: "Valider le taux" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.some(([a]) => a.chemin.endsWith("/validate"))).toBe(true);
    unmount();
    rendreEcran(<EcranTaux />, { url: "/finances/taux", session: { permissions: ["fee.read"] } });
    await screen.findByRole("table");
    expect(screen.queryByRole("button", { name: "Saisir un taux" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Valider/ })).not.toBeInTheDocument();
  });
});
