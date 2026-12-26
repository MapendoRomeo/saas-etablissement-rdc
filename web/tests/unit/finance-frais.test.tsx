/** Grille des frais, classes, versions et échéances (US-13-01, US-13-02). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranConfigurationFinances } from "@/features/finance/configuration";
import { FicheFacture } from "@/features/finance/fiche-facture";
import { ModifierFrais, NouveauFrais } from "@/features/finance/formulaire-frais";
import { CategoriesEleves, GrilleFrais } from "@/features/finance/grille-frais";
import { repartirEgalement } from "@/features/finance/repartition";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const FRAIS = {
  id: "f-1",
  academic_year_id: "a-2026",
  code: "MINERVAL",
  name: "Minerval annuel",
  fee_type: "tuition",
  amount_minor: 10_001,
  currency: "USD",
  mandatory: true,
  active: true,
  version: 4,
  applicabilities: [
    { class: null, grade: { id: "g-1", name: "1re secondaire" }, section: null, student_category: null, campus: null },
  ],
  installments: [
    { sequence: 1, label: "1re tranche", due_date: "2026-10-15", amount_minor: 6_001 },
    { sequence: 2, label: "2e tranche", due_date: "2027-02-15", amount_minor: 4_000 },
  ],
  used_by_invoices: 3,
};
const GRADE = { id: "g-1", name: "1re secondaire" };
const CLASSES = [
  { id: "c-a", display_name: "1re A", grade: GRADE, section: null, campus: null },
  { id: "c-b", display_name: "1re B", grade: GRADE, section: null, campus: null },
  { id: "c-z", display_name: "2e A", grade: { id: "g-2", name: "2e secondaire" }, section: null, campus: null },
];
const REFERENTIELS: ReponsesApi = {
  "GET /academics/structure": {
    corps: {
      levels: [
        {
          code: "secondaire",
          name: "Secondaire",
          cycles: [{ grades: [{ id: "g-1", name: "1re secondaire", active: true }] }],
        },
      ],
      sections: [{ id: "s-1", name: "Électronique", active: true }],
    },
  },
  "GET /academics/classes": { corps: { items: CLASSES } },
  "GET /students/categories": { corps: { items: [{ id: "k-1", name: "Internes", active: true }] } },
  "GET /school/campuses": { corps: { items: [] } },
};
const GERANT = {
  permissions: ["fee.read", "fee.manage", "academic.class.read", "student.read", "tenant.settings.read"],
};

/** Sans pause entre les frappes : ces parcours en comptent beaucoup. */
const clavier = () => userEvent.setup({ delay: null });

afterEach(() => vi.unstubAllGlobals());

describe("répartition en parts égales", () => {
  it("ne perd ni ne crée aucun centime", () => {
    expect(repartirEgalement(10_000, 3)).toEqual([3_334, 3_333, 3_333]);
    for (const [montant, nombre] of [[1, 7], [99_999, 12], [100, 1], [10_001, 24]] as const) {
      const parts = repartirEgalement(montant, nombre);
      expect(parts).toHaveLength(nombre);
      expect(parts.reduce((s, p) => s + p, 0)).toBe(montant);
      expect(Math.max(...parts) - Math.min(...parts)).toBeLessThanOrEqual(1);
    }
  });
});

describe("grille des frais", () => {
  it("décrit chaque frais et archive après confirmation", async () => {
    const user = clavier();
    const appels = simulerApi({
      "GET /finance/fees": { corps: { items: [FRAIS] } },
      "POST /finance/fees/f-1/archive": { corps: { ...FRAIS, active: false } },
    });
    rendreEcran(<GrilleFrais />, { session: GERANT });
    const tableau = await screen.findByRole("table", { name: "Frais de l'année" });
    expect(within(tableau).getByText("1re secondaire")).toBeInTheDocument();
    expect(within(tableau).getByText("2 échéances dès le 15/10/2026")).toBeInTheDocument();
    await user.click(within(tableau).getByRole("button", { name: "Actions pour Minerval annuel" }));
    await user.click(await screen.findByRole("menuitem", { name: "Archiver" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("3 factures existantes restent dues");
    await user.click(within(dialogue).getByRole("button", { name: "Archiver le frais" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.some(([a]) => a.chemin.endsWith("/archive"))).toBe(true);
  });
});

describe("versions d'un frais", () => {
  const FRAIS_RELEVE = { ...FRAIS, version: 3, amount_minor: 12_000 };
  const VERSIONS = {
    items: [
      {
        version: 2,
        content: { ...FRAIS, active: false },
        changed_by: { user_id: "u-2", label: "Grâce Kalala" },
        changed_at: "2026-11-20T10:00:00Z",
      },
      { version: 1, content: FRAIS, changed_by: null, changed_at: "2026-11-02T10:00:00Z" },
    ],
  };

  it("se relisent sans droit de modifier, avec leur montant et leur auteur", async () => {
    const user = clavier();
    simulerApi({
      "GET /finance/fees": { corps: { items: [FRAIS_RELEVE] } },
      "GET /finance/fees/f-1/versions": { corps: VERSIONS },
    });
    rendreEcran(<GrilleFrais />, { session: { permissions: ["fee.read"] } });
    const grille = await screen.findByRole("table", { name: "Frais de l'année" });
    await user.click(within(grille).getByRole("button", { name: "Actions pour Minerval annuel" }));
    expect((await screen.findAllByRole("menuitem")).map((action) => action.textContent)).toEqual([
      "Voir les versions",
    ]);
    await user.click(screen.getByRole("menuitem", { name: "Voir les versions" }));
    const dialogue = await screen.findByRole("dialog", { name: "Versions de « Minerval annuel »" });
    const versions = await within(dialogue).findByRole("table", { name: "Versions du frais" });
    const lignes = within(versions).getAllByRole("row").slice(1);
    expect(lignes).toHaveLength(3);
    expect(lignes[0]).toHaveTextContent(/En vigueur.*1re secondaire.*2 échéances dès le 15\/10\/2026.*120,00/);
    expect(lignes[1]).toHaveTextContent(/Archivé, remplacé le 20\/11\/2026 par Grâce Kalala.*100,01/);
    expect(lignes[2]).toHaveTextContent(/Remplacé le 02\/11\/2026/);
  });

  it("suivent un changement fait par un collègue depuis l'ouverture de la grille", async () => {
    const user = clavier();
    let grilleActuelle = { ...FRAIS, version: 2 };
    simulerApi({
      "GET /finance/fees": () => ({ corps: { items: [grilleActuelle] } }),
      "GET /finance/fees/f-1/versions": { corps: VERSIONS },
    });
    rendreEcran(<GrilleFrais />, { session: { permissions: ["fee.read"] } });
    const grille = await screen.findByRole("table", { name: "Frais de l'année" });
    grilleActuelle = FRAIS_RELEVE;
    await user.click(within(grille).getByRole("button", { name: "Actions pour Minerval annuel" }));
    await user.click(await screen.findByRole("menuitem", { name: "Voir les versions" }));
    const dialogue = await screen.findByRole("dialog");
    await waitFor(() => {
      const lignes = within(
        within(dialogue).getByRole("table", { name: "Versions du frais" }),
      ).getAllByRole("row");
      expect(lignes).toHaveLength(4);
      expect(lignes[1]).toHaveTextContent(/En vigueur.*120,00/);
    });
  });

  it("disent où lire les changements d'avant l'historique", async () => {
    const user = clavier();
    simulerApi({
      "GET /finance/fees": { corps: { items: [{ ...FRAIS, version: 5 }] } },
      "GET /finance/fees/f-1/versions": { corps: { items: [] } },
    });
    rendreEcran(<GrilleFrais />, { session: { permissions: ["fee.read"] } });
    const grille = await screen.findByRole("table", { name: "Frais de l'année" });
    await user.click(within(grille).getByRole("button", { name: "Actions pour Minerval annuel" }));
    await user.click(await screen.findByRole("menuitem", { name: "Voir les versions" }));
    expect(
      await screen.findByText("Les changements plus anciens se lisent dans le journal d'audit."),
    ).toBeInTheDocument();
  });

  it("n'existent ni pour un frais jamais modifié, ni pour une famille", async () => {
    simulerApi({
      "GET /finance/fees": {
        corps: {
          items: [
            { ...FRAIS, id: "f-2", version: 1 },
            { ...FRAIS, id: "f-3", used_by_invoices: undefined },
          ],
        },
      },
    });
    rendreEcran(<GrilleFrais />, { session: { permissions: ["fee.read"] } });
    await screen.findByRole("table", { name: "Frais de l'année" });
    expect(screen.queryByRole("button", { name: /^Actions pour/ })).not.toBeInTheDocument();
  });
});

describe("échéance des lignes d'une facture", () => {
  it("s'affiche pour chaque frais facturé", async () => {
    const ligne = (id: string, description: string, due_date: string) => ({
      id, description, due_date,
      quantity: 1, unit_amount_minor: 5_000, discount_minor: 0, total_minor: 5_000, discounts: [],
    });
    simulerApi({
      "GET /finance/invoices/x-1": {
        corps: {
          id: "x-1",
          number: "FAC-2026-00001",
          student: { id: "e-1", matricule: "ELV-2026-00001", display_name: "Kabila Aline" },
          class: { id: "c-a", display_name: "1re A" },
          year: { id: "a-2026", name: "2026-2027" },
          issue_date: "2026-10-01",
          due_date: "2027-02-15",
          next_due_date: "2026-10-15",
          currency: "USD",
          subtotal_minor: 10_000,
          discount_minor: 0,
          total_minor: 10_000,
          paid_minor: 0,
          balance_minor: 10_000,
          overdue_minor: 0,
          overdue: false,
          status: "issued",
          void_reason: null,
          voided_at: null,
          created_at: "2026-10-01T09:00:00Z",
          version: 2,
          lines: [ligne("l-1", "Minerval", "2027-02-15"), ligne("l-2", "Inscription", "2026-10-15")],
          installments: [],
          payments: [],
        },
      },
    });
    rendreEcran(<FicheFacture id="x-1" />, {
      url: "/finances/factures/x-1",
      session: { permissions: ["invoice.read"] },
    });
    const lignes = within(await screen.findByRole("table", { name: "Lignes de la facture" }));
    expect(lignes.getByRole("columnheader", { name: "Échéance" })).toBeInTheDocument();
    expect(lignes.getByRole("row", { name: /Minerval.*15\/02\/2027/ })).toBeInTheDocument();
    expect(lignes.getByRole("row", { name: /Inscription.*15\/10\/2026/ })).toBeInTheDocument();
  });
});

describe("configuration des finances", () => {
  it("réserve l'encaissement à ceux qui le gèrent", async () => {
    simulerApi({ "GET /finance/fees": { corps: { items: [FRAIS] } } });
    const { unmount } = rendreEcran(<EcranConfigurationFinances />, {
      url: "/configuration/finances",
      session: { permissions: ["fee.read"] },
    });
    await screen.findByRole("table", { name: "Frais de l'année" });
    const onglets = () => screen.getAllByRole("tab").map((onglet) => onglet.textContent);
    expect(onglets()).toEqual(["Frais", "Catégories d'élèves"]);
    expect(screen.queryByRole("link", { name: "Ajouter un frais" })).not.toBeInTheDocument();
    unmount();
    rendreEcran(<EcranConfigurationFinances />, { url: "/configuration/finances", session: GERANT });
    expect(await screen.findByRole("link", { name: "Ajouter un frais" })).toHaveAttribute(
      "href",
      "/configuration/finances/frais/nouveau",
    );
    expect(onglets()).toEqual(["Frais", "Catégories d'élèves", "Encaissement", "Règles"]);
  });
});

describe("catégories d'élèves, vues des frais", () => {
  const ouvrir = (items: object[], permissions: string[]) => {
    simulerApi({
      "GET /finance/fees": { corps: { items: [FRAIS] } },
      "GET /students/categories": { corps: { items } },
    });
    return rendreEcran(<CategoriesEleves />, {
      url: "/configuration/finances?onglet=categories",
      session: { permissions },
    });
  };

  it("mènent à l'écran où elles se créent", async () => {
    const { unmount } = ouvrir([], ["fee.read", "fee.manage", "student.read"]);
    expect(await screen.findByRole("link", { name: "Créer une catégorie" })).toHaveAttribute(
      "href",
      "/configuration/listes",
    );
    unmount();
    const lecture = ouvrir([], ["fee.read", "student.read"]);
    await screen.findByText("Aucune catégorie d'élèves.");
    expect(screen.queryByRole("link")).toBeNull();
    lecture.unmount();
    ouvrir(
      [
        { id: "k-1", code: "INTERNES", name: "Internes", active: true },
        { id: "k-2", code: "DEMI", name: "Demi-pension", active: false },
      ],
      ["fee.read", "fee.manage", "student.read"],
    );
    expect(await screen.findByText("Demi-pension")).toBeInTheDocument();
    expect(screen.getByText("Désactivée")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Gérer les catégories" })).toHaveAttribute(
      "href",
      "/configuration/listes",
    );
  });
});

describe("formulaire d'un frais", () => {
  /** Saisie commune : nom, type et montant. */
  async function saisir() {
    const user = clavier();
    const appels = simulerApi({ ...REFERENTIELS, "POST /finance/fees": { statut: 201, corps: FRAIS } });
    rendreEcran(<NouveauFrais />, { url: "/configuration/finances/frais/nouveau", session: GERANT });
    await user.type(await screen.findByLabelText("Nom"), "Frais d'été");
    await user.click(screen.getByLabelText("Type"));
    await user.click(await screen.findByRole("option", { name: "Activité" }));
    await user.type(screen.getByLabelText("Montant par élève"), "100");
    return { user, appels };
  }

  it("propose un code, et donne tout le montant à une échéance unique", async () => {
    const { user, appels } = await saisir();
    expect(screen.getByLabelText("Code")).toHaveValue("FRAIS-D-ETE");
    // Une échéance unique reprend le montant.
    expect(screen.getByLabelText("Montant (USD)")).toHaveValue("100");
    await user.type(screen.getByLabelText("Au plus tard le"), "2026-10-15");
    await user.click(screen.getByRole("button", { name: "Ajouter le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    expect(appels.mock.calls.find(([a]) => a.methode === "POST")![0].corps).toMatchObject({
      code: "FRAIS-D-ETE",
      amount_minor: 10_000,
      installments: [{ due_date: "2026-10-15", amount_minor: 10_000 }],
    });
  });

  it("limite un frais aux élèves d'une section de l'école", async () => {
    const user = clavier();
    simulerApi(REFERENTIELS);
    rendreEcran(<NouveauFrais />, { url: "/configuration/finances/frais/nouveau", session: GERANT });
    await user.click(await screen.findByRole("button", { name: "Limiter à certains élèves" }));
    await user.click(screen.getByLabelText(/^Section/));
    expect(await screen.findByRole("option", { name: "Électronique" })).toBeInTheDocument();
  });

  it("ne parle de campus que si l'école en a plusieurs", async () => {
    const user = clavier();
    const campus = (...noms: string[]) => ({
      ...REFERENTIELS,
      "GET /school/campuses": {
        corps: { items: noms.map((name) => ({ id: name, name, active: true })) },
      },
    });
    const criteres = async (...noms: string[]) => {
      simulerApi(campus(...noms));
      const { unmount } = rendreEcran(<NouveauFrais />, {
        url: "/configuration/finances/frais/nouveau",
        session: GERANT,
      });
      await user.click(await screen.findByRole("button", { name: "Limiter à certains élèves" }));
      await screen.findByLabelText(/^Catégorie d'élèves/);
      const present = screen.queryByLabelText(/^Campus/) !== null;
      unmount();
      return present;
    };
    expect(await criteres("Principal")).toBe(false);
    expect(await criteres("Principal", "Limete")).toBe(true);
  });

  it("vise plusieurs classes, croisées avec une catégorie d'élèves", async () => {
    const { user, appels } = await saisir();
    await user.type(screen.getByLabelText("Au plus tard le"), "2026-10-15");
    await user.click(screen.getByRole("button", { name: "Limiter à certains élèves" }));
    const classes = screen.getByRole("combobox", { name: /^Classes/ });
    for (const nom of ["1re A", "1re B"]) {
      await user.click(classes);
      await user.click(await screen.findByRole("option", { name: nom }));
    }
    // Une classe choisie ne se repropose pas, et son grade est connu.
    await user.click(classes);
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["2e A"]);
    await user.keyboard("{Escape}");
    expect(screen.queryByLabelText(/^Grade/)).not.toBeInTheDocument();
    await user.click(screen.getByLabelText(/^Catégorie d'élèves/));
    await user.click(await screen.findByRole("option", { name: "Internes" }));
    await user.click(screen.getByRole("button", { name: "Ajouter le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    const internes = { level: null, grade_id: null, section_id: null, student_category_id: "k-1", campus_id: null };
    const { applicabilities } = appels.mock.calls.find(([a]) => a.methode === "POST")![0]
      .corps as { applicabilities: unknown };
    expect(applicabilities).toEqual([
      { ...internes, class_id: "c-a" },
      { ...internes, class_id: "c-b" },
    ]);
  });

  it("vise tout un niveau, seulement si l'école en a plusieurs", async () => {
    const user = clavier();
    simulerApi(REFERENTIELS);
    const { unmount } = rendreEcran(<NouveauFrais />, {
      url: "/configuration/finances/frais/nouveau",
      session: GERANT,
    });
    await user.click(await screen.findByRole("button", { name: "Limiter à certains élèves" }));
    await screen.findByLabelText(/^Grade/);
    expect(screen.queryByLabelText(/^Niveau/)).not.toBeInTheDocument();
    unmount();

    const secondaire = {
      code: "secondaire",
      name: "Secondaire",
      cycles: [{ grades: [{ id: "g-1", name: "1re secondaire", active: true }] }],
    };
    const appels = simulerApi({
      ...REFERENTIELS,
      "GET /academics/structure": {
        corps: {
          levels: [
            { code: "primaire", name: "Primaire", cycles: [{ grades: [] }] },
            // Un niveau sans cycle n'est pas ouvert dans cette école.
            { code: "maternelle", name: "Maternelle", cycles: [] },
            secondaire,
          ],
          sections: [],
        },
      },
      "GET /finance/fees": {
        corps: {
          items: [
            {
              ...FRAIS,
              applicabilities: [
                { class: null, level: "primaire", grade: null, section: null, student_category: null, campus: null },
              ],
            },
          ],
        },
      },
      "PUT /finance/fees/f-1": { corps: FRAIS },
    });
    rendreEcran(<ModifierFrais id="f-1" />, { url: "/configuration/finances/frais/f-1", session: GERANT });
    const niveau = await screen.findByLabelText(/^Niveau/);
    await waitFor(() => expect(niveau).toHaveTextContent("Primaire"));
    await user.click(niveau);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Tous",
      "Primaire",
      "Secondaire",
    ]);
    await user.click(screen.getByRole("option", { name: "Secondaire" }));
    await user.click(screen.getByRole("button", { name: "Enregistrer le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    const { applicabilities } = appels.mock.calls.find(([a]) => a.methode === "PUT")![0]
      .corps as { applicabilities: unknown };
    expect(applicabilities).toEqual([
      { level: "secondaire", grade_id: null, section_id: null, student_category_id: null, campus_id: null, class_id: null },
    ]);
  });

  it("ne propose que les classes du grade choisi", async () => {
    const user = clavier();
    simulerApi(REFERENTIELS);
    rendreEcran(<NouveauFrais />, { url: "/configuration/finances/frais/nouveau", session: GERANT });
    await user.click(await screen.findByRole("button", { name: "Limiter à certains élèves" }));
    await user.click(screen.getByLabelText(/^Grade/));
    await user.click(await screen.findByRole("option", { name: "1re secondaire" }));
    await user.click(screen.getByRole("combobox", { name: /^Classes/ }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["1re A", "1re B"]);
    await user.keyboard("{Escape}");
    // La seule ligne retirée, le frais concerne de nouveau toute l'école.
    await user.click(screen.getByRole("button", { name: "Retirer la ligne de critères 1" }));
    expect(screen.getByRole("button", { name: "Limiter à certains élèves" })).toBeInTheDocument();
  });

  it("oublie le grade choisi d'abord dès qu'une classe est retenue", async () => {
    const { user, appels } = await saisir();
    await user.type(screen.getByLabelText("Au plus tard le"), "2026-10-15");
    await user.click(screen.getByRole("button", { name: "Limiter à certains élèves" }));
    await user.click(screen.getByLabelText(/^Grade/));
    await user.click(await screen.findByRole("option", { name: "1re secondaire" }));
    // Le grade n'est plus à l'écran : il ne cache pas les autres classes et ne s'enregistre pas.
    for (const nom of ["1re A", "2e A"]) {
      await user.click(screen.getByRole("combobox", { name: /^Classes/ }));
      await user.click(await screen.findByRole("option", { name: nom }));
    }
    await user.click(screen.getByRole("button", { name: "Ajouter le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    const aucun = { level: null, grade_id: null, section_id: null, student_category_id: null, campus_id: null };
    const { applicabilities } = appels.mock.calls.find(([a]) => a.methode === "POST")![0]
      .corps as { applicabilities: unknown };
    expect(applicabilities).toEqual([
      { ...aucun, class_id: "c-a" },
      { ...aucun, class_id: "c-z" },
    ]);
  });

  it("dit que les classes n'ont pas pu être lues, et permet de réessayer", async () => {
    const user = clavier();
    const appels = simulerApi({
      ...REFERENTIELS,
      "GET /academics/classes": { statut: 500, corps: { code: "INTERNAL", message: "Panne." } },
    });
    rendreEcran(<NouveauFrais />, { url: "/configuration/finances/frais/nouveau", session: GERANT });
    expect(await screen.findByText("Les classes n'ont pas pu être chargées.")).toBeInTheDocument();
    const lectures = () => appels.mock.calls.filter(([a]) => a.chemin.startsWith("/academics/classes")).length;
    const avant = lectures();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() => expect(lectures()).toBeGreaterThan(avant));
  });

  it("place le refus d'un critère sous les classes, sans nom technique", async () => {
    const user = clavier();
    simulerApi({
      ...REFERENTIELS,
      "GET /finance/fees": { corps: { items: [FRAIS] } },
      "PUT /finance/fees/f-1": {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "Certaines informations sont invalides.",
          details: ["applicabilities : la même combinaison figure deux fois."],
        },
      },
    });
    rendreEcran(<ModifierFrais id="f-1" />, { url: "/configuration/finances/frais/f-1", session: GERANT });
    await user.click(await screen.findByRole("button", { name: "Enregistrer le frais" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: /^Classes/ })).toHaveAccessibleDescription(
        /la même combinaison figure deux fois/,
      ),
    );
    expect(screen.queryByText(/applicabilities/)).not.toBeInTheDocument();
  });

  it("réunit les classes d'un frais déjà facturé et dit ce qui ne changera pas", async () => {
    const user = clavier();
    const critere = { class: null, grade: null, section: null, student_category: null, campus: null };
    const frais = {
      ...FRAIS,
      used_by_invoices: 12,
      applicabilities: [
        { ...critere, class: { id: "c-a", display_name: "1re A" } },
        { ...critere, student_category: { id: "k-1", name: "Internes" } },
        { ...critere, class: { id: "c-b", display_name: "1re B" } },
      ],
    };
    const appels = simulerApi({
      ...REFERENTIELS,
      "GET /finance/fees": { corps: { items: [frais] } },
      "PUT /finance/fees/f-1": { corps: { ...frais, version: 5 } },
    });
    rendreEcran(<ModifierFrais id="f-1" />, { url: "/configuration/finances/frais/f-1", session: GERANT });
    expect(
      await screen.findByText("12 factures gardent l'ancien montant ; le nouveau vaut pour les suivantes."),
    ).toBeInTheDocument();
    const [ligneClasses, ligneInternes] = screen.getAllByRole("group", { name: /^Ligne de critères/ });
    expect(ligneInternes).toBeDefined();
    const choisies = within(ligneClasses!).getByRole("list", { name: "Classes choisies" });
    expect(within(choisies).getAllByRole("listitem").map((classe) => classe.textContent)).toEqual([
      "1re A",
      "1re B",
    ]);
    await user.click(within(choisies).getByRole("button", { name: "Retirer 1re B" }));
    expect(within(ligneClasses!).getByRole("combobox", { name: /^Classes/ })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Enregistrer le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    const aucun = { level: null, grade_id: null, section_id: null, student_category_id: null, campus_id: null };
    expect(appels.mock.calls.find(([a]) => a.methode === "PUT")![0].corps).toMatchObject({
      version: 4,
      applicabilities: [
        { ...aucun, class_id: "c-a" },
        { ...aucun, class_id: null, student_category_id: "k-1" },
      ],
    });
  });

  it("répartit les échéances et refuse une somme fausse", async () => {
    const { user, appels } = await saisir();
    await user.click(screen.getByRole("button", { name: "Ajouter une échéance" }));
    await user.click(screen.getByRole("button", { name: "Ajouter une échéance" }));
    await user.click(screen.getByRole("button", { name: "Répartir en parts égales" }));
    const montants = screen.getAllByLabelText("Montant (USD)");
    expect(montants.map((champ) => (champ as HTMLInputElement).value)).toEqual(["33,34", "33,33", "33,33"]);
    const dates = screen.getAllByLabelText("Au plus tard le");
    for (const [rang, date] of ["2026-10-15", "2026-12-15", "2027-02-15"].entries()) {
      await user.type(dates[rang]!, date);
    }
    await user.clear(montants[2]!);
    await user.type(montants[2]!, "30");
    await user.click(screen.getByRole("button", { name: "Ajouter le frais" }));
    await waitFor(() =>
      expect(montants[2]).toHaveAccessibleDescription(
        /Il manque 3,33.USD pour atteindre le montant du frais/,
      ),
    );
    expect(appels.mock.calls.some(([a]) => a.methode === "POST")).toBe(false);

    await user.clear(montants[2]!);
    await user.type(montants[2]!, "33,33");
    await user.click(screen.getByRole("button", { name: "Ajouter le frais" }));
    await waitFor(() => expect(window.location.pathname).toBe("/configuration/finances"));
    expect(appels.mock.calls.find(([a]) => a.methode === "POST")![0].corps).toMatchObject({
      code: "FRAIS-D-ETE",
      fee_type: "activity",
      amount_minor: 10_000,
      currency: "USD",
      mandatory: true,
      applicabilities: [],
      year_id: "a-2026",
      installments: [
        { label: null, due_date: "2026-10-15", amount_minor: 3_334 },
        { label: null, due_date: "2026-12-15", amount_minor: 3_333 },
        { label: null, due_date: "2027-02-15", amount_minor: 3_333 },
      ],
    });
  });

  it("renvoie la version lue et explique un conflit", async () => {
    const user = clavier();
    const appels = simulerApi({
      ...REFERENTIELS,
      "GET /finance/fees": { corps: { items: [FRAIS] } },
      "PUT /finance/fees/f-1": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.",
          details: [],
        },
      },
    });
    rendreEcran(<ModifierFrais id="f-1" />, { url: "/configuration/finances/frais/f-1", session: GERANT });
    expect(await screen.findByText("Frais déjà facturé")).toBeInTheDocument();
    expect(screen.getByLabelText("Code")).toHaveValue("MINERVAL");
    await user.click(screen.getByRole("button", { name: "Enregistrer le frais" }));
    expect(await screen.findByText(/a été modifié entre-temps/)).toBeInTheDocument();
    expect(appels.mock.calls.find(([a]) => a.methode === "PUT")![0].corps).toMatchObject({
      version: 4,
      applicabilities: [{ grade_id: "g-1", section_id: null, student_category_id: null, campus_id: null }],
    });
  });
});
