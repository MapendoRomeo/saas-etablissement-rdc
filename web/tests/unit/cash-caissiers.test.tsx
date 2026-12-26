/** Caissiers d'une caisse : les choisir, et savoir pourquoi on n'ouvre pas (US-13-01). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranCaisse } from "@/features/cash/caisse";
import { ConfigurationCaisse } from "@/features/cash/configuration-caisse";
import type { Caisse } from "@/features/cash/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const GRACE = { user_id: "u-2", label: "Grâce Kalala" };
const HENRI = { user_id: "u-3", label: "Henri Ngoy" };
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
  last_closing_balance_minor: null,
  version: 3,
};
const RESERVEE: Caisse = { ...CAISSE, cashiers: [GRACE, HENRI], can_open: false };

afterEach(() => vi.unstubAllGlobals());

describe("caissiers d'une caisse, à la configuration", () => {
  function configurer(caisses: Caisse[], enregistrement?: ReponsesApi[string]) {
    const appels = simulerApi({
      "GET /finance/payment-methods": { corps: { items: [] } },
      "GET /finance/cash-registers": { corps: { items: caisses } },
      "GET /finance/cash-registers/cashiers": { corps: { items: [GRACE, HENRI] } },
      "POST /finance/cash-registers": { statut: 201, corps: CAISSE },
      "PUT /finance/cash-registers/c-1": enregistrement ?? { corps: CAISSE },
    });
    rendreEcran(<ConfigurationCaisse />, {
      url: "/configuration/finances",
      session: { permissions: ["fee.manage"] },
    });
    return {
      user: userEvent.setup(),
      envois: () =>
        appels.mock.calls
          .map(([appel]) => appel)
          .filter(({ methode }) => methode !== "GET")
          .map(({ corps }) => corps),
    };
  }
  async function modifier(user: ReturnType<typeof userEvent.setup>) {
    await user.click(
      (await screen.findAllByRole("button", { name: "Modifier Guichet USD" }))[0]!,
    );
    return within(await screen.findByRole("dialog", { name: "Modifier « Guichet USD »" }));
  }

  it("dit qui ouvre chaque caisse", async () => {
    configurer([CAISSE, { ...RESERVEE, id: "c-2", name: "Guichet CDF" }]);
    const tableau = await screen.findByRole("table", { name: "Caisses" });
    expect(
      within(tableau).getByRole("row", { name: /^Guichet USD/ }),
    ).toHaveTextContent("Tous les caissiers");
    expect(
      within(tableau).getByRole("row", { name: /^Guichet CDF/ }),
    ).toHaveTextContent("Grâce Kalala et Henri Ngoy");
  });

  it("réserve une caisse aux personnes cochées, au moins une", async () => {
    const { user, envois } = configurer([CAISSE]);
    const feuille = await modifier(user);
    expect(feuille.getByRole("radio", { name: "Tous" })).toBeChecked();
    expect(feuille.queryByRole("checkbox")).not.toBeInTheDocument();

    await user.click(feuille.getByRole("radio", { name: "Certains" }));
    const personnes = await feuille.findByRole("group", { name: "Personnes" });
    expect(within(personnes).getAllByRole("checkbox")).toHaveLength(2);
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    expect(
      await feuille.findByRole("link", {
        name: "Personnes : Choisissez au moins une personne.",
      }),
    ).toBeInTheDocument();
    expect(envois()).toHaveLength(0);

    await user.click(feuille.getByRole("checkbox", { name: "Henri Ngoy" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() =>
      expect(envois()).toEqual([
        {
          name: "Guichet USD",
          currency: "USD",
          active: true,
          campus_id: null,
          version: 3,
          cashier_ids: ["u-3"],
        },
      ]),
    );
  });

  it("rend la caisse à toute personne qui encaisse", async () => {
    const { user, envois } = configurer([RESERVEE]);
    const feuille = await modifier(user);
    expect(feuille.getByRole("radio", { name: "Certains" })).toBeChecked();
    expect(await feuille.findByRole("checkbox", { name: "Grâce Kalala" })).toBeChecked();
    await user.click(feuille.getByRole("radio", { name: "Tous" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() => expect(envois()).toMatchObject([{ cashier_ids: [] }]));
  });

  it("crée une caisse ouverte à tous si rien n'est choisi", async () => {
    const { user, envois } = configurer([]);
    await user.click(await screen.findByRole("button", { name: "Ajouter une caisse" }));
    const feuille = within(await screen.findByRole("dialog", { name: "Ajouter une caisse" }));
    await user.type(feuille.getByLabelText("Nom"), "Annexe");
    await user.click(feuille.getByRole("radio", { name: "USD" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() =>
      expect(envois()).toEqual([
        { name: "Annexe", currency: "USD", campus_id: null, active: true },
      ]),
    );
  });

  it("choisit son campus, quand l'école en a plusieurs", async () => {
    const PRINCIPAL = { id: "k-1", name: "Principal", active: true };
    const LIMETE = { id: "k-2", name: "Limete", active: true };
    const ouvrir = (campus: object[]) => {
      const appels = simulerApi({
        "GET /finance/payment-methods": { corps: { items: [] } },
        "GET /finance/cash-registers": { corps: { items: [CAISSE] } },
        "GET /school/campuses": { corps: { items: campus } },
        "PUT /finance/cash-registers/c-1": { corps: CAISSE },
      });
      const { unmount } = rendreEcran(<ConfigurationCaisse />, {
        url: "/configuration/finances",
        session: { permissions: ["fee.manage", "tenant.settings.read"] },
      });
      return { appels, unmount, user: userEvent.setup() };
    };
    // Un seul site : rien à choisir, ni colonne ni champ.
    const seul = ouvrir([PRINCIPAL]);
    const simple = await modifier(seul.user);
    expect(simple.queryByLabelText(/^Campus/)).not.toBeInTheDocument();
    seul.unmount();

    const { appels, user } = ouvrir([PRINCIPAL, LIMETE]);
    const tableau = await screen.findByRole("table", { name: "Caisses" });
    expect(
      await within(tableau).findByRole("columnheader", { name: "Campus" }),
    ).toBeInTheDocument();
    expect(within(tableau).getByText("Toute l'école")).toBeInTheDocument();
    const feuille = await modifier(user);
    await user.click(feuille.getByLabelText(/^Campus/));
    await user.click(await screen.findByRole("option", { name: "Limete" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([{ methode }]) => methode === "PUT")?.[0].corps,
      ).toMatchObject({ campus_id: "k-2", version: 3 }),
    );
  });

  it("garde à l'écran un caissier qui n'encaisse plus, et la raison du refus", async () => {
    const raison = "retirez Ruth Kabeya : seule une personne qui encaisse peut être caissier.";
    const { user, envois } = configurer(
      [{ ...RESERVEE, cashiers: [{ user_id: "u-9", label: "Ruth Kabeya" }] }],
      ({ corps }) =>
        (corps as { cashier_ids: string[] }).cashier_ids.includes("u-9")
          ? {
              statut: 422,
              corps: {
                code: "VALIDATION_ERROR",
                message: "Certaines informations sont invalides.",
                details: [`cashier_ids : ${raison}`],
              },
            }
          : { corps: RESERVEE },
    );
    const feuille = await modifier(user);
    const partie = await feuille.findByRole("checkbox", { name: /^Ruth Kabeya/ });
    expect(partie).toBeChecked();
    expect(partie).toHaveAccessibleName("Ruth Kabeya · n'encaisse plus");
    await user.click(feuille.getByRole("checkbox", { name: "Grâce Kalala" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    expect(
      await feuille.findByRole("link", { name: `Personnes : ${raison}` }),
    ).toBeInTheDocument();

    await user.click(partie);
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() => expect(envois()).toHaveLength(2));
    expect(envois()[1]).toMatchObject({ cashier_ids: ["u-2"] });
  });

  it("met hors service une caisse dont le seul caissier est parti, sans toucher à sa liste", async () => {
    const { user, envois } = configurer([
      { ...RESERVEE, cashiers: [{ user_id: "u-9", label: "Ruth Kabeya" }] },
    ]);
    const feuille = await modifier(user);
    await user.click(feuille.getByRole("switch", { name: "Caisse en service" }));
    await user.click(feuille.getByRole("button", { name: "Enregistrer la caisse" }));
    await waitFor(() =>
      expect(envois()).toEqual([
        { name: "Guichet USD", currency: "USD", active: false, campus_id: null, version: 3 },
      ]),
    );
  });
});

describe("caisse réservée, au moment d'ouvrir", () => {
  function afficher(caisse: Caisse, permissions: string[], ouverture?: ReponsesApi[string]) {
    simulerApi({
      "GET /finance/cash-registers": { corps: { items: [caisse] } },
      "GET /finance/cash-sessions/current": { corps: { items: [] } },
      "GET /finance/cash-sessions": {
        corps: { items: [], page: 1, page_size: 10, total: 0 },
      },
      ...(ouverture && { "POST /finance/cash-sessions/open": ouverture }),
    });
    return rendreEcran(<EcranCaisse />, {
      url: "/finances/caisse",
      session: { permissions },
    });
  }
  const ligne = async () => within(await screen.findByRole("list", { name: "Caisses fermées" }));

  it("se voit, sans bouton d'ouverture, avec la phrase qui l'explique", async () => {
    afficher(RESERVEE, ["payment.create"]);
    const caisses = await ligne();
    expect(caisses.getByRole("heading", { name: "Guichet USD" })).toBeInTheDocument();
    expect(
      caisses.getByText(
        "Réservée à Grâce Kalala et Henri Ngoy. Pour l'ouvrir, adressez-vous à la personne qui configure les caisses.",
      ),
    ).toBeInTheDocument();
    expect(caisses.queryByRole("button")).not.toBeInTheDocument();
    expect(caisses.queryByRole("link")).not.toBeInTheDocument();
  });

  it("mène à ses caissiers la personne qui configure les caisses", async () => {
    afficher(RESERVEE, ["payment.create", "fee.manage"]);
    const caisses = await ligne();
    expect(caisses.getByText("Réservée à Grâce Kalala et Henri Ngoy.")).toBeInTheDocument();
    expect(
      caisses.getByRole("link", { name: "Modifier les caissiers" }),
    ).toHaveAttribute("href", "/configuration/finances?onglet=encaissement");
    expect(caisses.queryByRole("button")).not.toBeInTheDocument();
  });

  it("ne dit rien à qui n'encaisse pas, et s'ouvre pour ses caissiers", async () => {
    const { unmount } = afficher(RESERVEE, ["expense.read"]);
    expect((await ligne()).queryByText(/Réservée/)).not.toBeInTheDocument();
    unmount();

    afficher({ ...RESERVEE, can_open: true }, ["payment.create"]);
    const caisses = await ligne();
    expect(caisses.getByRole("button", { name: "Ouvrir la caisse" })).toBeInTheDocument();
    expect(caisses.queryByText(/Réservée/)).not.toBeInTheDocument();
  });

  it("montre le refus d'une caisse réservée entre-temps, et met sa ligne à jour", async () => {
    const user = userEvent.setup();
    const message =
      "La caisse « Guichet USD » est réservée à d'autres caissiers. Pour l'ouvrir, adressez-vous à la personne qui configure les caisses.";
    let reservee = false;
    simulerApi({
      "GET /finance/cash-registers": () => ({
        corps: { items: [reservee ? RESERVEE : CAISSE] },
      }),
      "GET /finance/cash-sessions/current": { corps: { items: [] } },
      "GET /finance/cash-sessions": {
        corps: { items: [], page: 1, page_size: 10, total: 0 },
      },
      "POST /finance/cash-sessions/open": () => {
        reservee = true;
        return {
          statut: 403,
          corps: { code: "CASHIER_NOT_ALLOWED", message, details: [] },
        };
      },
    });
    rendreEcran(<EcranCaisse />, {
      url: "/finances/caisse",
      session: { permissions: ["payment.create"] },
    });
    await user.click((await ligne()).getByRole("button", { name: "Ouvrir la caisse" }));
    const feuille = within(await screen.findByRole("dialog"));
    await user.type(feuille.getByLabelText("Fonds de caisse compté"), "0");
    await user.click(feuille.getByRole("button", { name: "Ouvrir la caisse" }));
    expect(await feuille.findByText(message)).toBeInTheDocument();
    // Derrière le panneau, la ligne a déjà changé ; le refus, lui, reste à lire.
    expect(
      await screen.findByText(/^Réservée à Grâce Kalala et Henri Ngoy\./),
    ).toBeInTheDocument();
    expect(feuille.getByText(message)).toBeInTheDocument();
    await user.click(feuille.getByRole("button", { name: "Annuler" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect((await ligne()).queryByRole("button")).not.toBeInTheDocument();
  });
});
