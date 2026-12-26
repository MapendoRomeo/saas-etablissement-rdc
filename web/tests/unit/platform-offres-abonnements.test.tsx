import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  EcranAbonnements,
  resumerBilan,
} from "@/features/abonnements/abonnements";
import { FicheAbonnement } from "@/features/abonnements/fiche-abonnement";
import { EcranOffres } from "@/features/abonnements/offres";
import type {
  Abonnement,
  ModuleCatalogue,
  Offre,
} from "@/features/abonnements/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const MODULES: ModuleCatalogue[] = [
  { code: "school", name: "Établissement", description: "Socle.", core: true },
  { code: "finance", name: "Finances", description: "Frais.", core: false },
  { code: "payroll", name: "Paie", description: "Paie.", core: false },
];

const OFFRE: Offre = {
  id: "o-1",
  code: "ESSENTIEL",
  name: "Essentielle",
  description: null,
  billing_interval: "monthly",
  price_minor: 12_550,
  currency: "USD",
  max_students: 300,
  trial_days: 30,
  payment_terms_days: 10,
  grace_days: 5,
  reminder_days: 7,
  active: true,
  modules: ["school", "finance"],
  subscriber_count: 2,
  version: 3,
};

const ABONNEMENT: Abonnement = {
  id: "a-1",
  tenant: { id: "t-9", code: "lumiere", name: "Institut Lumière", status: "active" },
  plan: { id: "o-1", code: "ESSENTIEL", name: "Essentielle" },
  status: "active",
  billing_interval: "monthly",
  price_minor: 12_550,
  currency: "USD",
  max_students: 300,
  student_count: 312,
  student_count_at: "2026-12-24T05:00:00Z",
  start_date: "2026-12-01",
  trial_end: null,
  current_period_start: "2026-12-01",
  current_period_end: "2026-12-31",
  days_left: 7,
  due_soon: true,
  auto_renew: true,
  grace_until: null,
  cancellation_requested_at: null,
  ended_at: null,
  overdue_invoices: 0,
  modules: ["school", "finance"],
  version: 4,
  events: [
    {
      id: "e-1",
      type: "created",
      from_status: null,
      to_status: "active",
      reason: null,
      details: {},
      automatic: false,
      actor: "agent@plateforme.example",
      created_at: "2026-12-01T08:00:00Z",
    },
  ],
};

/** Délais proposés par les paramètres de la plateforme. */
const DELAIS = { trial_days: 21, grace_days: 12 };

const SYNTHESE = {
  open: 12,
  trial: 0,
  past_due: 1,
  suspended: 0,
  due_soon: 2,
  without_subscription: 3,
};

const LISTE = {
  corps: { items: [ABONNEMENT], page: 1, page_size: 25, total: 1, summary: SYNTHESE },
};
const ADMIN = {
  platform_permissions: ["saas.plan.manage", "saas.subscription.manage"],
};

afterEach(() => vi.unstubAllGlobals());

describe("offres de la plateforme", () => {
  it("crée une offre avec les valeurs saisies, prix en unité mineure", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/plans": {
        corps: { items: [], modules: MODULES, defaults: DELAIS },
      },
      "POST /platform/plans": { statut: 201, corps: OFFRE },
    });
    rendreEcran(<EcranOffres />, { url: "/plateforme/plans", session: ADMIN });
    await user.click(await screen.findByRole("button", { name: "Créer une offre" }));
    const panneau = await screen.findByRole("dialog", { name: "Créer une offre" });
    // L'essai et la grâce viennent des paramètres de la plateforme ; le prix se décide.
    expect(within(panneau).getByLabelText("Prix par période")).toHaveValue("");
    expect(within(panneau).getByLabelText("Essai, en jours")).toHaveValue("21");
    expect(within(panneau).getByLabelText("Délai de grâce, en jours")).toHaveValue("12");
    // Un abonnement se facture en dollars : aucune devise à choisir.
    expect(within(panneau).queryByRole("radio", { name: "CDF" })).toBeNull();

    await user.type(within(panneau).getByLabelText("Nom"), "Essentielle");
    await user.type(within(panneau).getByLabelText("Code"), "essentiel");
    await user.click(within(panneau).getByRole("radio", { name: "Mensuel" }));
    await user.type(within(panneau).getByLabelText("Prix par période"), "125,50");
    await user.click(within(panneau).getByRole("checkbox", { name: "Finances" }));
    for (const [champ, valeur] of [
      ["Délai de paiement, en jours", "10"],
      ["Rappel, en jours", "7"],
    ] as const) {
      await user.type(within(panneau).getByLabelText(champ), valeur);
    }
    await user.click(within(panneau).getByRole("button", { name: "Enregistrer l'offre" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      name: "Essentielle",
      code: "essentiel",
      description: null,
      billing_interval: "monthly",
      price_minor: 12_550,
      currency: "USD",
      max_students: null,
      modules: ["finance"],
      trial_days: 21,
      grace_days: 12,
    });
  });

  it("garde la devise d'une offre d'avant la règle, et retire une offre avec sa version", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/plans": {
        corps: {
          items: [{ ...OFFRE, currency: "CDF", price_minor: 250_000 }],
          modules: MODULES,
          defaults: DELAIS,
        },
      },
      "PUT /platform/plans/o-1": { corps: { ...OFFRE, active: false } },
    });
    rendreEcran(<EcranOffres />, { url: "/plateforme/plans", session: ADMIN });
    const tableau = await screen.findByRole("table", {
      name: "Offres de la plateforme",
    });
    expect(within(tableau).getByText(/250\s000 CDF par mois/)).toBeInTheDocument();

    const menu = () => screen.getAllByRole("button", { name: "Actions pour Essentielle" })[0]!;
    await user.click(menu());
    await user.click(await screen.findByRole("menuitem", { name: "Modifier" }));
    const panneau = await screen.findByRole("dialog", { name: "Modifier l'offre" });
    // Ses délais sont les siens, pas ceux qu'on propose aujourd'hui.
    expect(within(panneau).getByLabelText("Délai de grâce, en jours")).toHaveValue("5");
    const prix = within(panneau).getByLabelText("Prix par période");
    await user.clear(prix);
    await user.type(prix, "2500,50");
    await user.click(within(panneau).getByRole("button", { name: "Enregistrer l'offre" }));
    expect(
      (await within(panneau).findAllByText(/les francs n'ont pas de centimes/)).length,
    ).toBeGreaterThan(0);
    expect(appels.mock.calls.every(([appel]) => appel.methode === "GET")).toBe(true);
    await user.click(within(panneau).getByRole("button", { name: "Fermer" }));

    await user.click(menu());
    await user.click(await screen.findByRole("menuitem", { name: "Ne plus proposer" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].methode).toBe("GET"),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "PUT")![0];
    expect(envoi.corps).toMatchObject({ active: false, version: 3 });
  });
});

describe("abonnements des établissements", () => {
  it("met en avant les alertes et l'échéance proche", async () => {
    simulerApi({ "GET /platform/subscriptions": LISTE });
    rendreEcran(<EcranAbonnements />, {
      url: "/plateforme/abonnements",
      session: ADMIN,
    });
    expect(await screen.findByText("12 abonnements en cours")).toBeInTheDocument();
    expect(screen.getByText("3 établissements sans abonnement")).toBeInTheDocument();
    const tableau = screen.getByRole("table", { name: "Abonnements des établissements" });
    expect(
      within(tableau).getByRole("link", { name: "Institut Lumière" }),
    ).toHaveAttribute("href", "/plateforme/abonnements/a-1");
    expect(within(tableau).getByText("31/12/2026, dans 7 jours")).toBeInTheDocument();
    expect(within(tableau).getByText(/312 sur 300, dépassé/)).toBeInTheDocument();
  });

  it("abonne un établissement trouvé par recherche, même au-delà du centième", async () => {
    const user = userEvent.setup();
    const ecole = (rang: number) => ({
      id: `t-${rang}`,
      code: `ecole-${rang}`,
      name: `École ${rang}`,
      status: "active",
    });
    simulerApi({
      "GET /platform/subscriptions": LISTE,
      "GET /platform/plans": {
        corps: { items: [OFFRE], modules: MODULES, defaults: DELAIS },
      },
      "GET /platform/subscriptions/unsubscribed": ({ recherche }) => {
        const cherche = recherche.get("q");
        return {
          corps: {
            items: cherche ? [ecole(140)] : [ecole(1)],
            page: 1,
            page_size: 20,
            total: cherche ? 1 : 140,
          },
        };
      },
    });
    rendreEcran(<EcranAbonnements />, {
      url: "/plateforme/abonnements",
      session: ADMIN,
    });
    await user.click(
      (await screen.findAllByRole("button", { name: "Abonner un établissement" }))[0]!,
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Abonner un établissement",
    });
    const choix = await within(panneau).findByRole("combobox", {
      name: "Établissement",
    });
    await user.type(choix, "140");
    await user.click(await screen.findByRole("option", { name: /École 140/ }));
    expect(choix).toHaveValue("École 140");
  });

  it("laisse le comptable consulter sans proposer d'action", async () => {
    simulerApi({ "GET /platform/subscriptions": LISTE });
    rendreEcran(<EcranAbonnements />, {
      url: "/plateforme/abonnements",
      session: { platform_permissions: ["saas.subscription.read"] },
    });
    await screen.findByText("12 abonnements en cours");
    expect(
      screen.queryByRole("button", { name: "Abonner un établissement" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Appliquer les échéances" }),
    ).not.toBeInTheDocument();
  });

  it("applique les échéances et dit ce qui a changé, échecs compris", async () => {
    const bilan = {
      processed: 12,
      renewed: 2,
      invoices_issued: 2,
      past_due: 1,
      suspended: 0,
      regularized: 0,
      ended: 0,
      reminded: 0,
      failed: 1,
    };
    expect(resumerBilan(bilan)).toBe(
      "12 abonnements vérifiés : 2 factures émises, 1 abonnement en retard, 1 abonnement non traité, à relancer.",
    );
    expect(
      resumerBilan({ ...bilan, invoices_issued: 0, past_due: 0, failed: 0 }),
    ).toBe("12 abonnements vérifiés, rien à changer.");
  });

  it("résilie avec un motif et la version lue", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/subscriptions/a-1": { corps: ABONNEMENT },
      "GET /platform/plans": {
        corps: { items: [OFFRE], modules: MODULES, defaults: DELAIS },
      },
      "POST /platform/subscriptions/a-1/cancel": { corps: ABONNEMENT },
    });
    rendreEcran(<FicheAbonnement id="a-1" />, {
      url: "/plateforme/abonnements/a-1",
      session: ADMIN,
    });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Institut Lumière" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Établissement, Finances")).toBeInTheDocument();
    // Qui a décidé, et non « la plateforme ».
    expect(screen.getAllByText("agent@plateforme.example").length).toBeGreaterThan(0);
    await user.click(
      screen.getByRole("button", { name: "Autres actions sur l'abonnement" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Résilier" }));
    const panneau = await screen.findByRole("dialog", {
      name: "Résilier l'abonnement",
    });
    expect(within(panneau).getByText(/^Envoyé à la direction/)).toBeInTheDocument();
    const envoyer = within(panneau).getByRole("button", {
      name: "Résilier l'abonnement",
    });
    await user.click(envoyer);
    expect(
      (await within(panneau).findAllByText(/Indiquez le motif/)).length,
    ).toBeGreaterThan(0);
    await user.type(within(panneau).getByLabelText("Motif"), "Départ de l'école");
    await user.click(envoyer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      reason: "Départ de l'école",
      version: 4,
      immediate: false,
    });
  });
});
