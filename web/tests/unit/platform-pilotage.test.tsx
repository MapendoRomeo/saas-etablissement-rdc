import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { Abonnement } from "@/features/abonnements/types";
import type {
  ComptePlateforme,
  DepensePlateforme,
  FicheEcole,
  MessagePlateforme,
  Reglages,
  ResultatPlateforme,
  VueEnsemble,
} from "@/features/plateforme/donnees";
import { EcranComptes } from "@/features/plateforme/comptes";
import { FicheDeLEcole } from "@/features/plateforme/fiche-ecole";
import { ACTIONS_PLATEFORME, EcranJournal } from "@/features/plateforme/journal";
import { EcranMessages } from "@/features/plateforme/messages";
import { EcranReglages } from "@/features/plateforme/reglages";
import { EcranResultat, bornes } from "@/features/plateforme/resultat";
import { EcranVueEnsemble } from "@/features/plateforme/vue-ensemble";
import { rendreEcran, simulerApi } from "../aide/ecran";

const ADMIN = {
  roles: [],
  platform_permissions: [
    "saas.stats.read",
    "saas.tenant.read",
    "saas.tenant.approve",
    "saas.tenant.suspend",
    "saas.tenant.archive",
    "saas.plan.manage",
    "saas.subscription.read",
    "saas.subscription.manage",
    "saas.billing.read",
    "saas.settings.manage",
    "saas.admin.manage",
    "saas.support.access",
  ],
};
const COMPTABLE = {
  roles: [],
  platform_permissions: [
    "saas.stats.read",
    "saas.billing.read",
    "saas.billing.manage",
    "saas.expense.manage",
    "saas.report.export",
  ],
};
const page = <T,>(items: T[], total = items.length) => ({
  corps: { items, page: 1, page_size: 25, total },
});
/** Ce que l'API répond à un geste sensible sans identité confirmée. */
const A_CONFIRMER = {
  statut: 401,
  corps: { code: "STEP_UP_REQUIRED", message: "À confirmer.", details: [] },
};
const confirmer = async (user: ReturnType<typeof userEvent.setup>) => {
  const dialogue = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
  await user.type(within(dialogue).getByLabelText(/Mot de passe/), "secret-de-test");
  await user.click(within(dialogue).getByRole("button", { name: "Confirmer" }));
};

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => "blob:document");
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const VUE: VueEnsemble = {
  schools: { total: 14, active: 9, configuration: 2, suspended: 2, archived: 1 },
  active_students: 4_210,
  accounts: { active: 380, seen_30_days: 245 },
  subscriptions: { trial: 3, active: 6, past_due: 1, suspended: 2, without: 1 },
  due_30_days: {
    total: 9,
    items: [
      {
        subscription_id: "a-1",
        tenant: { id: "t-9", name: "Institut Lumière" },
        plan: "Essentielle",
        status: "trial",
        due_on: "2026-12-31",
        days_left: 5,
        closes: true,
      },
      {
        subscription_id: "a-2",
        tenant: { id: "t-8", name: "École du Lac" },
        plan: "Essentielle",
        status: "active",
        due_on: "2027-01-10",
        days_left: 15,
        closes: false,
      },
    ],
  },
  receivables: [
    { currency: "USD", outstanding_minor: 30_000, overdue_minor: 10_000, overdue_count: 1 },
    { currency: "CDF", outstanding_minor: 90_000, overdue_minor: 0, overdue_count: 0 },
  ],
  recent_schools: [
    { id: "t-9", name: "Institut Lumière", status: "suspended", created_at: "2026-12-20T09:00:00Z" },
  ],
  incidents: { abandoned_tasks: 0, worker_silent_seconds: 12, last_message: null },
};

describe("tableau de bord de la plateforme", () => {
  const rendre = (vue: VueEnsemble, session = ADMIN) => {
    simulerApi({ "GET /platform/overview": { corps: vue } });
    return rendreEcran(<EcranVueEnsemble />, { url: "/plateforme", session });
  };

  it("donne les totaux, ce qui se ferme, et une somme par devise", async () => {
    rendre(VUE);
    expect(await screen.findByText("sur 14 écoles créées")).toBeInTheDocument();
    expect(screen.getByText(/^4\s210$/)).toBeInTheDocument();
    expect(screen.getByText("1 école sans abonnement")).toBeInTheDocument();
    const etats = screen.getByRole("region", { name: "Écoles par état" });
    expect(
      within(etats).getByRole("img", { name: "Suspendues : 2 sur 14" }),
    ).toBeInTheDocument();

    const echeances = screen.getByRole("table", {
      name: "Abonnements qui arrivent à échéance",
    });
    const essai = within(echeances).getByRole("link", { name: "Institut Lumière" });
    expect(essai).toHaveAttribute("href", "/plateforme/abonnements/a-1");
    expect(within(echeances).getAllByText("L'accès se ferme")).toHaveLength(1);
    expect(within(echeances).getAllByText("Se renouvelle")).toHaveLength(1);
    expect(screen.getByText("Les 2 plus proches sur 9")).toBeInTheDocument();

    const impayes = screen.getByRole("table", { name: "Sommes à recevoir, par devise" });
    expect(within(impayes).getByText("300,00 USD")).toBeInTheDocument();
    expect(within(impayes).getByText(/^90\s000 CDF$/)).toBeInTheDocument();
    expect(screen.queryByRole("alert")).toBeNull();
    // Sans incident, l'écran le dit aussi.
    expect(screen.getByText(/^Aucun : les envois et les échéances fonctionnent/)).toBeInTheDocument();
  });

  it("dit d'un impayé que l'accès se ferme, à la fin du délai de grâce", async () => {
    const [essai] = VUE.due_30_days.items;
    rendre({
      ...VUE,
      due_30_days: {
        total: 1,
        items: [{ ...essai!, status: "past_due", due_on: "2027-01-04", closes: true }],
      },
    });
    const echeances = await screen.findByRole("table", {
      name: "Abonnements qui arrivent à échéance",
    });
    expect(within(echeances).getByText("Impayé : l'accès se ferme")).toBeInTheDocument();
    expect(within(echeances).getAllByText("04/01/2027").length).toBeGreaterThan(0);
    expect(within(echeances).queryByText("Se renouvelle")).toBeNull();
  });

  it("signale un traitement arrêté et des envois abandonnés", async () => {
    const { unmount } = rendre({
      ...VUE,
      incidents: {
        abandoned_tasks: 3,
        worker_silent_seconds: 7_300,
        last_message: {
          id: "m-1",
          title: "Panne des envois",
          created_at: "2026-12-20T08:00:00Z",
        },
      },
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "ne répond plus depuis 2 heures",
    );
    expect(
      screen.getByText("3 envois ou traitements abandonnés depuis sept jours."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^Aucun : les envois/)).toBeNull();
    // Les écoles en ont-elles été prévenues ?
    expect(screen.getByText(/Panne des envois/)).toHaveTextContent("le 20/12/2026");
    expect(screen.getByRole("link", { name: "Messages aux écoles" })).toHaveAttribute(
      "href",
      "/plateforme/messages",
    );
    unmount();
    rendre({ ...VUE, incidents: { ...VUE.incidents, worker_silent_seconds: null } });
    expect(await screen.findByRole("alert")).toHaveTextContent("n'a jamais démarré");
  });

  it("n'ouvre au super-comptable que les écrans qu'il peut lire", async () => {
    rendre(VUE, COMPTABLE);
    await screen.findByText("sur 14 écoles créées");
    expect(screen.queryByRole("link", { name: "Écoles ouvertes" })).toBeNull();
    // L'école récente reste nommée, sans lien vers une fiche qu'il n'ouvrirait pas.
    const recentes = screen.getByRole("region", { name: "Dernières écoles créées" });
    expect(within(recentes).getByText("Institut Lumière")).toBeInTheDocument();
    expect(within(recentes).queryByRole("link")).toBeNull();
    expect(screen.queryByRole("link", { name: "Tous les abonnements" })).toBeNull();
    const echeances = screen.getByRole("table", {
      name: "Abonnements qui arrivent à échéance",
    });
    expect(within(echeances).queryByRole("link")).toBeNull();
    expect(screen.getByRole("link", { name: "Factures en retard" })).toHaveAttribute(
      "href",
      "/plateforme/factures?overdue=true",
    );
  });
});

const ABONNEMENT: Abonnement = {
  id: "a-1",
  tenant: { id: "t-9", code: "lumiere", name: "Institut Lumière", status: "active" },
  plan: { id: "o-1", code: "ESSENTIEL", name: "Essentielle" },
  status: "active",
  billing_interval: "monthly",
  price_minor: 12_550,
  currency: "USD",
  max_students: 300,
  student_count: 120,
  student_count_at: "2026-12-24T05:00:00Z",
  start_date: "2026-12-01",
  trial_end: null,
  current_period_start: "2026-12-01",
  current_period_end: "2026-12-31",
  days_left: 5,
  due_soon: true,
  auto_renew: true,
  grace_until: null,
  cancellation_requested_at: null,
  ended_at: null,
  overdue_invoices: 0,
  modules: ["school", "finance"],
  version: 4,
};
const ECOLE: FicheEcole = {
  id: "t-9",
  code: "lumiere",
  name: "Institut Lumière",
  status: "active",
  establishment_type: "secondaire",
  country: "CD",
  domain: "lumiere.example",
  activated_at: "2026-12-01T08:00:00Z",
  suspended_at: null,
  archived_at: null,
  created_at: "2026-11-28T08:00:00Z",
  updated_at: "2026-12-01T08:00:00Z",
  student_count: 120,
  account_count: 14,
  first_invitation: { status: "accepted", email: null, expires_at: null, owner_active: true },
  owners: ["direction@lumiere.example"],
  application_contact: {
    name: "Aline Mapendo",
    role: "Directrice",
    email: "aline@lumiere.example",
    phone: "0812 345 678",
    city: "Bukavu",
    province: "Sud-Kivu",
  },
  subscription: ABONNEMENT,
  invoices: { total: 0, items: [] },
  history: [
    {
      id: "h-2",
      action: "tenant.suspended",
      reason: null,
      cause: "expired",
      actor: null,
      automatic: true,
      created_at: "2026-12-10T08:00:00Z",
    },
    {
      id: "h-1",
      action: "tenant.activated",
      reason: "Dossier complet",
      cause: null,
      actor: "agent@plateforme.example",
      automatic: false,
      created_at: "2026-12-01T08:00:00Z",
    },
  ],
};
const OFFRES = { corps: { items: [], modules: [], defaults: { trial_days: 30, grace_days: 15 } } };

describe("fiche d'une école", () => {
  const rendre = (ecole: Partial<FicheEcole> = {}, session = ADMIN) => {
    const appels = simulerApi({
      "GET /platform/tenants/t-9": { corps: { ...ECOLE, ...ecole } },
      "GET /platform/plans": OFFRES,
      "GET /platform/subscriptions/unsubscribed": page([{ id: "t-9" }]),
      "GET /platform/tenants/t-9/data-exports": {
        corps: { owners: 1, available: true, limit: 20, items: [] },
      },
      "POST /platform/tenants/t-9/suspend": {
        corps: { tenant: ECOLE, previous_status: "active", sessions_revoked: 3 },
      },
    });
    rendreEcran(<FicheDeLEcole id="t-9" />, {
      url: "/plateforme/etablissements/t-9",
      session,
    });
    return appels;
  };

  it("réunit l'identité, les responsables, l'offre et l'historique avec ses auteurs", async () => {
    rendre();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Institut Lumière" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Secondaire")).toBeInTheDocument();
    expect(screen.getByText(/Congo/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "direction@lumiere.example" })).toHaveAttribute(
      "href",
      "mailto:direction@lumiere.example",
    );
    expect(screen.getByRole("link", { name: "0812 345 678" })).toBeInTheDocument();
    expect(screen.getByText("Essentielle")).toBeInTheDocument();
    const historique = screen.getByRole("table", { name: "États successifs de l'école" });
    expect(within(historique).getByText("Suspendue à la fin de l'abonnement")).toBeInTheDocument();
    expect(within(historique).getByText("Échéance automatique")).toBeInTheDocument();
    expect(within(historique).getByText("Dossier complet")).toBeInTheDocument();
    expect(within(historique).getByText("agent@plateforme.example")).toBeInTheDocument();
  });

  it("mène à toutes les factures de cette école, et d'elle seule", async () => {
    // Deux écoles peuvent porter le même nom, et une école en changer.
    rendre({ invoices: { total: 8, items: [] } });
    expect(await screen.findByRole("link", { name: "Les 8 factures" })).toHaveAttribute(
      "href",
      "/plateforme/factures?tenant_id=t-9",
    );
  });

  it("suspend avec un motif, dit qu'il part à la direction, puis relit la fiche", async () => {
    const user = userEvent.setup();
    const appels = rendre();
    await user.click(await screen.findByRole("button", { name: "Actions sur l'école" }));
    expect(screen.getByRole("menuitem", { name: "Voir au journal" })).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: "Suspendre l'école" }));
    const panneau = await screen.findByRole("dialog", { name: "Suspendre l'école" });
    expect(within(panneau).getByText(/Envoyé à la direction/)).toBeInTheDocument();
    const suspendre = within(panneau).getByRole("button", { name: "Suspendre l'école" });
    await user.click(suspendre);
    expect((await within(panneau).findAllByText(/Indiquez le motif/)).length).toBeGreaterThan(0);
    await user.type(within(panneau).getByLabelText("Motif"), "Dossier incomplet");
    await user.click(suspendre);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({ reason: "Dossier incomplet" });
    await waitFor(() =>
      expect(
        appels.mock.calls.filter(([appel]) => appel.chemin === "/platform/tenants/t-9"),
      ).toHaveLength(2),
    );
  });

  it("propose les gestes de l'abonnement au même endroit, et d'abonner une école qui n'en a pas", async () => {
    const user = userEvent.setup();
    rendre();
    await user.click(
      await screen.findByRole("button", { name: "Autres actions sur l'abonnement" }),
    );
    for (const geste of ["Changer d'offre", "Modifier les modules", "Suspendre", "Résilier"]) {
      expect(screen.getByRole("menuitem", { name: geste })).toBeInTheDocument();
    }
  });

  it("abonne l'école depuis sa fiche, sans la rechercher", async () => {
    const user = userEvent.setup();
    rendre({ subscription: null });
    await user.click(await screen.findByRole("button", { name: "Abonner cette école" }));
    const panneau = await screen.findByRole("dialog", { name: "Abonner cette école" });
    expect(await within(panneau).findByRole("combobox", { name: "Offre" })).toBeInTheDocument();
    expect(within(panneau).queryByRole("combobox", { name: "Établissement" })).toBeNull();
  });

  it("ne propose aucun geste sur une école archivée, ni sans le droit de le faire", async () => {
    const user = userEvent.setup();
    const seulement = (...platform_permissions: string[]) => ({ ...ADMIN, platform_permissions });
    const archivee = { status: "archived", subscription: null } as const;
    rendre(
      archivee,
      seulement("saas.tenant.read", "saas.tenant.suspend", "saas.tenant.archive", "saas.subscription.manage"),
    );
    await screen.findByRole("heading", { level: 1, name: "Institut Lumière" });
    expect(screen.queryByRole("button", { name: "Actions sur l'école" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Abonner cette école" })).toBeNull();
    cleanup();

    // Suspendre et archiver sont deux droits.
    rendre({}, seulement("saas.tenant.read", "saas.tenant.suspend"));
    await user.click(await screen.findByRole("button", { name: "Actions sur l'école" }));
    expect(screen.getAllByRole("menuitem").map((geste) => geste.textContent)).toEqual([
      "Suspendre l'école",
    ]);
  });
});

const DEPENSE: DepensePlateforme = {
  id: "d-1",
  number: "DS-2026-00001",
  category: "hosting",
  beneficiary: "Hébergeur",
  amount_minor: 12_050,
  currency: "USD",
  spent_on: "2026-12-05",
  reference: "FAC-9",
  reason: "Serveurs de décembre",
  reverses: null,
  reversed_by: null,
  recorded_by: "compta@plateforme.example",
};
const ANNULEE: DepensePlateforme = {
  ...DEPENSE,
  id: "d-2",
  number: "DS-2026-00002",
  beneficiary: "Transporteur",
  reversed_by: {
    id: "d-3",
    number: "DS-2026-00003",
    spent_on: "2026-12-06",
    reason: "Saisie en double",
  },
};
const RESULTAT: ResultatPlateforme = {
  from: "2026-01-01",
  to: "2026-12-31",
  currencies: [
    {
      currency: "USD",
      invoiced_minor: 50_000,
      collected_minor: 40_000,
      spent_minor: 52_050,
      result_minor: -12_050,
      months: [
        {
          month: "2026-12",
          invoiced_minor: 50_000,
          collected_minor: 40_000,
          spent_minor: 52_050,
          result_minor: -12_050,
        },
      ],
      spent_by_category: [{ category: "hosting", amount_minor: 52_050 }],
    },
    {
      currency: "CDF",
      invoiced_minor: 0,
      collected_minor: 0,
      spent_minor: 90_000,
      result_minor: -90_000,
      months: [],
      spent_by_category: [],
    },
  ],
};

describe("dépenses et résultat", () => {
  it("calcule ses bornes au calendrier, sans dépasser l'année", () => {
    expect(bornes("annee", "2026-03-15")).toEqual({ from: "2026-01", to: "2026-12" });
    expect(bornes("douze", "2026-03-15")).toEqual({ from: "2025-04", to: "2026-03" });
    expect(bornes("douze", "2026-12-01")).toEqual({ from: "2026-01", to: "2026-12" });
    expect(bornes("precedente", "2026-03-15")).toEqual({ from: "2025-01", to: "2025-12" });
  });

  it("montre le résultat par devise et l'exporte sur la même période", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/reports/result": { corps: RESULTAT },
      "GET /platform/reports/result/csv": () =>
        new Response("mois;devise", { headers: { "Content-Type": "text/csv" } }),
    });
    rendreEcran(<EcranResultat />, {
      url: "/plateforme/resultat?periode=precedente",
      session: COMPTABLE,
    });
    const mois = await screen.findByRole("table", { name: "Résultat par mois, en USD" });
    expect(within(mois).getByText("décembre 2026")).toBeInTheDocument();
    const total = within(mois).getByRole("row", { name: /^Total/ });
    expect(total).toHaveTextContent(/500,00 USD.*400,00 USD.*520,50 USD.*120,50 USD/);
    expect(screen.getByRole("heading", { name: "En francs congolais" })).toBeInTheDocument();
    // Un résultat par devise, jamais leur somme.
    expect(screen.getByText("Résultat en dollars").closest("div")).toHaveTextContent(
      "400,00 USD encaissés, 520,50 USD dépensés",
    );
    expect(screen.getByText("Résultat en francs congolais")).toBeInTheDocument();
    const annee = Number(new Date().getFullYear()) - 1;
    const lu = appels.mock.calls[0]![0].recherche;
    expect([lu.get("from"), lu.get("to")]).toEqual([`${annee}-01`, `${annee}-12`]);

    await user.click(screen.getByRole("button", { name: "Exporter" }));
    await user.click(await screen.findByRole("menuitem", { name: "Fichier CSV" }));
    await waitFor(() => expect(URL.createObjectURL).toHaveBeenCalled());
    const exporte = appels.mock.calls.at(-1)![0];
    expect(exporte.recherche.get("from")).toBe(`${annee}-01`);
  });

  it("enregistre une dépense avec une clé, en unité mineure", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/expenses": page<DepensePlateforme>([]),
      "POST /platform/expenses": { statut: 201, corps: DEPENSE },
    });
    rendreEcran(<EcranResultat />, {
      url: "/plateforme/resultat?onglet=depenses",
      session: COMPTABLE,
    });
    await user.click(await screen.findByRole("button", { name: "Enregistrer une dépense" }));
    const panneau = await screen.findByRole("dialog", { name: "Enregistrer une dépense" });
    await user.click(within(panneau).getByLabelText("Catégorie"));
    await user.click(await screen.findByRole("option", { name: "Hébergement" }));
    await user.type(within(panneau).getByLabelText("Bénéficiaire"), "Hébergeur");
    await user.type(within(panneau).getByLabelText("Montant"), "120,50");
    await user.type(within(panneau).getByLabelText("Motif"), "Serveurs de décembre");
    await user.click(within(panneau).getByRole("button", { name: "Enregistrer la dépense" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      category: "hosting",
      beneficiary: "Hébergeur",
      amount_minor: 12_050,
      currency: "USD",
      reference: null,
      reason: "Serveurs de décembre",
    });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("annule par une écriture inverse, une seule fois, et le montre", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/expenses": page([DEPENSE, ANNULEE]),
      "POST /platform/expenses/d-1/reverse": {
        statut: 201,
        corps: { expense: DEPENSE, reversal: { ...DEPENSE, number: "DS-2026-00004" } },
      },
    });
    rendreEcran(<EcranResultat />, {
      url: "/plateforme/resultat?onglet=depenses",
      session: COMPTABLE,
    });
    expect(
      (await screen.findAllByText("Annulée par DS-2026-00003. Saisie en double")).length,
    ).toBeGreaterThan(0);
    expect(
      screen.queryByRole("button", { name: "Actions pour la dépense DS-2026-00002" }),
    ).toBeNull();
    await user.click(
      screen.getAllByRole("button", { name: "Actions pour la dépense DS-2026-00001" })[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Annuler la dépense" }));
    const panneau = await screen.findByRole("dialog", { name: "Annuler la dépense" });
    expect(within(panneau).getByText(/les deux restent visibles/)).toBeInTheDocument();
    await user.type(within(panneau).getByLabelText("Motif de l'annulation"), "Mauvais montant");
    await user.click(within(panneau).getByRole("button", { name: "Annuler la dépense" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({ reason: "Mauvais montant" });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("trie les dépenses par leurs colonnes", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ "GET /platform/expenses": page([DEPENSE]) });
    rendreEcran(<EcranResultat />, {
      url: "/plateforme/resultat?onglet=depenses",
      session: COMPTABLE,
    });
    const tableau = await screen.findByRole("table", { name: "Dépenses de la plateforme" });
    expect(appels.mock.calls[0]![0].recherche.get("sort")).toBe("-spent_on");
    await user.click(within(tableau).getByRole("button", { name: /Montant/ }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toBe("amount"),
    );
  });
});

const MESSAGE: MessagePlateforme = {
  id: "m-1",
  title: "Maintenance dimanche",
  body: "Le service s'arrête de 6 h à 8 h.",
  to_all: true,
  sent_by: "agent@plateforme.example",
  created_at: "2026-12-20T08:00:00Z",
  school_count: 12,
  recipient_count: 15,
  pending_count: 0,
  without_recipient: 0,
  schools: [],
};

describe("messages aux écoles", () => {
  it("écrit à quelques écoles, choisies une par une", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/messages": page<MessagePlateforme>([]),
      "GET /platform/tenants": page([
        { id: "t-1", code: "horizon", name: "École Horizon" },
        { id: "t-2", code: "lac", name: "École du Lac" },
      ]),
      "POST /platform/messages": { statut: 201, corps: { ...MESSAGE, school_count: 1 } },
    });
    rendreEcran(<EcranMessages />, { url: "/plateforme/messages", session: ADMIN });
    await user.click(await screen.findByRole("button", { name: "Écrire aux écoles" }));
    const panneau = await screen.findByRole("dialog", { name: "Écrire aux écoles" });
    await user.type(within(panneau).getByLabelText("Titre"), "Maintenance dimanche");
    await user.type(within(panneau).getByLabelText("Message"), "Le service s'arrête une heure.");
    const envoyer = within(panneau).getByRole("button", { name: "Envoyer le message" });
    await user.click(envoyer);
    expect(
      (await within(panneau).findAllByText("Choisissez au moins une école.")).length,
    ).toBeGreaterThan(0);

    for (const nom of ["École Horizon", "École du Lac"]) {
      await user.click(within(panneau).getByRole("combobox", { name: "Écoles" }));
      await user.click(await screen.findByRole("option", { name: new RegExp(nom) }));
    }
    await user.click(within(panneau).getByRole("button", { name: "Retirer École du Lac" }));
    await user.click(envoyer);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      title: "Maintenance dimanche",
      body: "Le service s'arrête une heure.",
      tenant_ids: ["t-1"],
    });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("prévient avant d'écrire à toutes, et n'envoie alors aucune liste", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/messages": page([MESSAGE]),
      "POST /platform/messages": { statut: 201, corps: MESSAGE },
    });
    rendreEcran(<EcranMessages />, { url: "/plateforme/messages", session: ADMIN });
    await user.click(await screen.findByRole("button", { name: "Écrire aux écoles" }));
    const panneau = await screen.findByRole("dialog", { name: "Écrire aux écoles" });
    await user.type(within(panneau).getByLabelText("Titre"), "Panne");
    await user.type(within(panneau).getByLabelText("Message"), "Nous réparons.");
    await user.click(within(panneau).getByRole("radio", { name: "Toutes les écoles" }));
    expect(within(panneau).getByText("Ce message part à toutes les écoles.")).toBeInTheDocument();
    await user.click(within(panneau).getByRole("button", { name: "Envoyer le message" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({ title: "Panne", body: "Nous réparons." });
  });

  it("ne dit pas envoyé à toutes un message qui n'a pas atteint chaque école", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /platform/messages": page([MESSAGE]),
      "POST /platform/messages": {
        statut: 201,
        corps: { ...MESSAGE, id: "m-2", title: "Panne", pending_count: 2 },
      },
    });
    rendreEcran(
      <>
        <EcranMessages />
        <Toaster />
      </>,
      { url: "/plateforme/messages", session: ADMIN },
    );
    await user.click(await screen.findByRole("button", { name: "Écrire aux écoles" }));
    const panneau = await screen.findByRole("dialog", { name: "Écrire aux écoles" });
    await user.type(within(panneau).getByLabelText("Titre"), "Panne");
    await user.type(within(panneau).getByLabelText("Message"), "Nous réparons.");
    await user.click(within(panneau).getByRole("radio", { name: "Toutes les écoles" }));
    await user.click(within(panneau).getByRole("button", { name: "Envoyer le message" }));
    expect(await screen.findByText("Message envoyé à 10 écoles sur 12.")).toBeInTheDocument();
    // Ce qui reste s'ouvre aussitôt, avec le geste qui le termine.
    const detail = await screen.findByRole("dialog", { name: "Panne" });
    expect(within(detail).getByText("L'envoi s'est arrêté avant 2 écoles.")).toBeInTheDocument();
    expect(within(detail).getByRole("button", { name: "Terminer l'envoi" })).toBeInTheDocument();
  });

  it("montre le message parti quand la réponse s'est perdue, et ne le double pas", async () => {
    const user = userEvent.setup();
    let partis: MessagePlateforme[] = [];
    const cles: (string | null)[] = [];
    simulerApi({
      "GET /platform/messages": () => page(partis),
      "POST /platform/messages": ({ entetes }) => {
        cles.push(entetes.get("Idempotency-Key"));
        partis = [{ ...MESSAGE, title: "Panne", pending_count: 4 }];
        return cles.length === 1
          ? { statut: 504, corps: { code: "TIMEOUT", message: "Trop long.", details: [] } }
          : { statut: 201, corps: { ...MESSAGE, title: "Panne" } };
      },
    });
    rendreEcran(<EcranMessages />, { url: "/plateforme/messages", session: ADMIN });
    await user.click(await screen.findByRole("button", { name: "Écrire aux écoles" }));
    const panneau = await screen.findByRole("dialog", { name: "Écrire aux écoles" });
    await user.type(within(panneau).getByLabelText("Titre"), "Panne");
    await user.type(within(panneau).getByLabelText("Message"), "Nous réparons.");
    await user.click(within(panneau).getByRole("radio", { name: "Toutes les écoles" }));
    const envoyer = within(panneau).getByRole("button", { name: "Envoyer le message" });
    await user.click(envoyer);
    // Derrière le panneau, la liste dit déjà ce qui est parti et ce qui manque.
    expect((await screen.findAllByText("4 écoles non atteintes")).length).toBeGreaterThan(0);
    // Renvoyée telle quelle, la saisie garde sa clé : l'API reconnaît le même message.
    await user.click(envoyer);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cles).toHaveLength(2);
    expect(cles[1]).toBe(cles[0]);
  });

  it("dit qu'un envoi s'est arrêté en route et le termine", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /platform/messages": page([{ ...MESSAGE, pending_count: 2 }]),
      "POST /platform/messages/m-1/resume": { corps: MESSAGE },
    });
    rendreEcran(<EcranMessages />, { url: "/plateforme/messages", session: ADMIN });
    expect((await screen.findAllByText("2 écoles non atteintes")).length).toBeGreaterThan(0);
    await user.click(screen.getAllByRole("button", { name: "Maintenance dimanche" })[0]!);
    const panneau = await screen.findByRole("dialog", { name: "Maintenance dimanche" });
    await user.click(within(panneau).getByRole("button", { name: "Terminer l'envoi" }));
    await waitFor(() =>
      expect(within(panneau).queryByText(/s'est arrêté/)).not.toBeInTheDocument(),
    );
    expect(within(panneau).getByText("15 personnes prévenues")).toBeInTheDocument();
  });
});

const REGLAGES: Reglages = {
  publisher_name: "Éditeur",
  publisher_details: null,
  support_email: null,
  default_trial_days: 30,
  default_grace_days: 15,
  support_max_minutes: 480,
  version: 1,
};

describe("paramètres de la plateforme", () => {
  it("demande de confirmer son identité avant de changer le compte où payer", async () => {
    const user = userEvent.setup();
    let confirmee = false;
    const appels = simulerApi({
      "GET /platform/settings": { corps: REGLAGES },
      "PUT /platform/settings": () =>
        confirmee ? { corps: { ...REGLAGES, version: 2 } } : A_CONFIRMER,
      "POST /api/auth/step-up": () => {
        confirmee = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    rendreEcran(<EcranReglages />, { url: "/plateforme/parametres", session: ADMIN });
    await user.type(await screen.findByLabelText(/^Adresse et mentions/), "Banque du Fleuve");
    const enregistrer = screen.getByRole("button", { name: "Enregistrer les réglages" });
    await user.click(enregistrer);
    const dialogue = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.click(within(dialogue).getByRole("button", { name: "Annuler" }));
    expect((await screen.findAllByText(/rien n'a été enregistré/)).length).toBeGreaterThan(0);
    expect(confirmee).toBe(false);

    await user.click(enregistrer);
    await confirmer(user);
    const envois = () => appels.mock.calls.filter(([appel]) => appel.methode === "PUT");
    await waitFor(() => expect(envois()).toHaveLength(3));
    expect(envois()[2]![0].corps).toMatchObject({ publisher_details: "Banque du Fleuve" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("envoie la version lue ; une saisie devancée n'écrase rien et le dit", async () => {
    const user = userEvent.setup();
    let lus = REGLAGES;
    const appels = simulerApi({
      "GET /platform/settings": () => ({ corps: lus }),
      "PUT /platform/settings": () => {
        lus = { ...REGLAGES, publisher_name: "Nom d'une collègue", version: 2 };
        return {
          statut: 409,
          corps: { code: "VERSION_CONFLICT", message: "Déjà modifié.", details: [] },
        };
      },
    });
    rendreEcran(<EcranReglages />, { url: "/plateforme/parametres", session: ADMIN });
    const nom = await screen.findByLabelText("Nom de l'éditeur");
    await user.clear(nom);
    await user.type(nom, "Mon nom");
    await user.click(screen.getByRole("button", { name: "Enregistrer les réglages" }));
    expect(
      await screen.findByText("Une autre personne vient de changer ces réglages."),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByLabelText("Nom de l'éditeur")).toHaveValue("Nom d'une collègue"),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "PUT")![0];
    expect(envoi.corps).toEqual({
      publisher_name: "Mon nom",
      publisher_details: null,
      support_email: null,
      default_trial_days: 30,
      default_grace_days: 15,
      support_max_minutes: 480,
      version: 1,
    });
  });
});

const MOI: ComptePlateforme = {
  user_id: "u-1",
  email: "moi@plateforme.example",
  status: "active",
  mfa_enabled: true,
  last_login_at: "2026-12-24T08:00:00Z",
  mine: true,
  roles: [{ code: "SUPER_ADMIN", granted_at: "2026-10-01T08:00:00Z", granted_by: null }],
};
const COLLEGUE: ComptePlateforme = {
  ...MOI,
  user_id: "u-2",
  email: "collegue@plateforme.example",
  mine: false,
  mfa_enabled: false,
  last_login_at: null,
  roles: [
    {
      code: "SUPER_COMPTABLE",
      granted_at: "2026-12-01T08:00:00Z",
      granted_by: "moi@plateforme.example",
    },
  ],
};

describe("comptes de la plateforme", () => {
  /** L'API réclame une identité confirmée avant d'accorder ou de retirer. */
  const api = (cle: string, reponse: { statut?: number; corps: unknown }) => {
    let confirmee = false;
    return simulerApi({
      "GET /platform/accounts": page([MOI, COLLEGUE]),
      [cle]: () => (confirmee ? reponse : A_CONFIRMER),
      "POST /api/auth/step-up": () => {
        confirmee = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
  };

  it("invite une adresse après confirmation, et dit si l'e-mail n'est pas parti", async () => {
    const user = userEvent.setup();
    const appels = api("POST /platform/accounts", {
      statut: 201,
      corps: { account: COLLEGUE, email_sent: false },
    });
    rendreEcran(<EcranComptes />, { url: "/plateforme/comptes", session: ADMIN });
    await user.click(await screen.findByRole("button", { name: "Donner un accès" }));
    const panneau = await screen.findByRole("dialog", { name: "Donner un accès à la plateforme" });
    await user.type(
      within(panneau).getByLabelText("Adresse e-mail"),
      "collegue@plateforme.example",
    );
    await user.click(within(panneau).getByLabelText("Rôle"));
    await user.click(await screen.findByRole("option", { name: "Super-comptable" }));
    await user.type(within(panneau).getByLabelText("Motif"), "Nouvelle recrue");
    await user.click(within(panneau).getByRole("button", { name: "Donner l'accès" }));
    await confirmer(user);
    expect(
      await screen.findByText("collegue@plateforme.example est super-comptable."),
    ).toBeInTheDocument();
    expect(screen.getByText(/L'e-mail n'a pas pu partir/)).toBeInTheDocument();
    const envois = appels.mock.calls.filter(([a]) => a.chemin === "/platform/accounts" && a.methode === "POST");
    expect(envois).toHaveLength(2);
    expect(envois[1]![0].corps).toEqual({
      email: "collegue@plateforme.example",
      role: "SUPER_COMPTABLE",
      reason: "Nouvelle recrue",
    });
  });

  it("retire le rôle d'un autre, jamais le sien", async () => {
    const user = userEvent.setup();
    const appels = api("POST /platform/accounts/u-2/revoke", {
      corps: { account: { ...COLLEGUE, roles: [] }, email_sent: true },
    });
    rendreEcran(<EcranComptes />, { url: "/plateforme/comptes", session: ADMIN });
    expect((await screen.findAllByText("Jamais connecté")).length).toBeGreaterThan(0);
    await user.click(
      screen.getAllByRole("button", { name: "Actions pour moi@plateforme.example" })[0]!,
    );
    expect(screen.getAllByRole("menuitem").map((geste) => geste.textContent)).toEqual([
      "Voir ses actes au journal",
      "Voir ce qui le concerne",
    ]);
    await user.keyboard("{Escape}");
    await user.click(
      screen.getAllByRole("button", { name: "Actions pour collegue@plateforme.example" })[0]!,
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Retirer le rôle super-comptable" }),
    );
    const panneau = await screen.findByRole("dialog", { name: "Retirer un rôle" });
    await user.type(within(panneau).getByLabelText("Motif"), "Fin de mission");
    await user.click(within(panneau).getByRole("button", { name: "Retirer le rôle" }));
    await confirmer(user);
    expect(
      await screen.findByText("collegue@plateforme.example n'est plus super-comptable."),
    ).toBeInTheDocument();
    const envoi = appels.mock.calls.filter(([a]) => a.chemin.endsWith("/revoke")).at(-1)![0];
    expect(envoi.corps).toEqual({ role: "SUPER_COMPTABLE", reason: "Fin de mission" });
  });
});

describe("journal de la plateforme", () => {
  const ACTE = {
    id: "j-1",
    created_at: "2026-12-20T08:00:00Z",
    actor_user_id: "u-1",
    actor_email: "moi@plateforme.example",
    action: "tenant.suspended",
    result: "success",
    resource_type: "tenant",
    resource_id: "0192aaaa-0000-7000-8000-000000000001",
    request_id: "req_1",
    ip_address: null,
    device: null,
    before_data: null,
    after_data: { status: "suspended" },
    metadata: { reason: "Dossier incomplet" },
    tenant: { id: "t-9", name: "Institut Lumière" },
  };

  it("ne propose que les actes que l'API rend ici", () => {
    const codes = ACTIONS_PLATEFORME.map(({ code }) => code);
    expect(codes).toContain("saas_expense.recorded");
    expect(codes).toContain("iam.platform_access_granted");
    expect(codes).not.toContain("tenant.education_levels_updated");
    expect(codes).not.toContain("iam.login_succeeded");
    expect(codes).not.toContain("student.created");
  });

  it("garde ses filtres dans l'adresse, et suit un seul objet depuis son détail", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/audit/events": page([ACTE]),
      "GET /platform/accounts": page([MOI, COLLEGUE]),
      "GET /platform/tenants/t-9": { corps: { name: "Institut Lumière" } },
    });
    rendreEcran(<EcranJournal />, {
      url: "/plateforme/journal?tenant_id=t-9&result=success&target_user_id=u-2",
      session: ADMIN,
    });
    expect(await screen.findByText("collegue@plateforme.example")).toBeInTheDocument();
    expect((await screen.findAllByText("Dossier incomplet")).length).toBeGreaterThan(0);
    const premier = appels.mock.calls.find(([a]) => a.chemin === "/platform/audit/events")![0];
    expect(premier.recherche.get("tenant_id")).toBe("t-9");
    expect(premier.recherche.get("result")).toBe("success");
    expect(premier.recherche.get("target_user_id")).toBe("u-2");
    await user.click(screen.getByRole("button", { name: "Retirer ce filtre (école)" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("tenant_id")).toBeNull(),
    );

    await user.click(screen.getAllByRole("button", { name: "Établissement suspendu" })[0]!);
    const panneau = await screen.findByRole("dialog", { name: "Établissement suspendu" });
    expect(within(panneau).getByText("moi@plateforme.example")).toBeInTheDocument();
    await user.click(
      within(panneau).getByRole("button", { name: "Voir tout ce qui concerne cet objet" }),
    );
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("resource_id")).toBe(ACTE.resource_id),
    );
    expect(appels.mock.calls.at(-1)![0].recherche.get("result")).toBeNull();
  });
});
