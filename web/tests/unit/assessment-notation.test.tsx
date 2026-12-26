/** Configuration de la notation. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranNotation } from "@/features/assessment/notation";
import { erreursEchelle } from "@/features/assessment/notation-appreciations";
import { rendreEcran, simulerApi } from "../aide/ecran";

afterEach(() => vi.unstubAllGlobals());

const direction = { permissions: ["tenant.settings.update"] };
const CATEGORIES = [
  { id: "ca-1", code: "TJ", name: "Travaux journaliers", kind: "continuous" },
  { id: "ca-2", code: "EXAM", name: "Examen", kind: "exam" },
  { id: "ca-3", code: "REP", name: "Repêchage", kind: "remedial" },
].map((c, index) => ({
  ...c,
  sequence: index + 1,
  active: true,
  used: index === 0,
  version: 1,
}));
const STRUCTURE = {
  levels: [
    {
      cycles: [
        {
          grades: [
            { id: "g-1", name: "1re secondaire", active: true, section_ids: ["s-1"] },
            { id: "g-2", name: "2e secondaire", active: true, section_ids: [] },
          ],
        },
      ],
    },
  ],
  sections: [{ id: "s-1", name: "Électronique", active: true }],
};

describe("notation", () => {
  it("propose des catégories de départ sans les imposer", async () => {
    const user = userEvent.setup();
    const creees: unknown[] = [];
    simulerApi({
      "GET /assessment/categories": () => ({
        corps: { items: creees.length === 3 ? CATEGORIES : [] },
      }),
      "POST /assessment/categories": (appel) => {
        creees.push(appel.corps);
        return { statut: 201, corps: {} };
      },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation",
      session: direction,
    });
    expect(
      await screen.findByRole("button", { name: "Créer les miennes" }),
    ).toBeInTheDocument();
    expect(creees).toHaveLength(0);
    await user.click(
      screen.getByRole("button", { name: "Créer ces trois catégories" }),
    );
    expect(
      await screen.findByRole("table", { name: "Catégories d'évaluation" }),
    ).toBeInTheDocument();
    expect(creees).toMatchObject([
      { code: "TJ", kind: "continuous", academic_year_id: "a-2026" },
      { code: "EXAM", kind: "exam" },
      { code: "REP", kind: "remedial" },
    ]);
  });

  it("enregistre un barème avec les maxima du modèle choisi", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/categories": { corps: { items: CATEGORIES } },
      "GET /assessment/schemes": { corps: { items: [] } },
      "GET /academics/structure": { corps: STRUCTURE },
      "GET /academics/subjects": { corps: { items: [] } },
      "POST /assessment/schemes": { statut: 201, corps: { id: "b-1" } },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation?onglet=baremes",
      session: direction,
    });
    const ajouter = await screen.findAllByRole("button", {
      name: "Ajouter un barème",
    });
    await user.click(ajouter[0]!);
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un barème",
    });
    expect(
      within(feuille).getByLabelText(/Maximum, Travaux journaliers/),
    ).toHaveValue("10");
    await user.click(within(feuille).getByRole("radio", { name: "20 / 40" }));
    expect(
      within(feuille).getByLabelText(/Maximum, Examen/),
    ).toHaveValue("40");
    // Le traitement des absences est un choix de l'école, jamais implicite.
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le barème" }),
    );
    expect(
      within(feuille).getByLabelText("Élève absent à une évaluation"),
    ).toHaveAccessibleDescription("Choisissez comment compter une absence.");
    await user.click(
      within(feuille).getByLabelText("Élève absent à une évaluation"),
    );
    await user.click(
      await screen.findByRole("option", {
        name: "L'évaluation ne compte pas pour lui",
      }),
    );
    await user.click(within(feuille).getByLabelText("Grade"));
    await user.click(
      await screen.findByRole("option", { name: "1re secondaire" }),
    );
    expect(within(feuille).getByLabelText(/Section/)).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le barème" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toMatchObject({
        grade_id: "g-1",
        section_id: null,
        subject_id: null,
        maxima_scheme: "20_20_40_80",
        absence_rule: "exclude",
        remedial_enabled: false,
        remedial_max_percentage: null,
        pass_threshold: "50",
        categories: [
          { category_id: "ca-1", max_score: "20" },
          { category_id: "ca-2", max_score: "40" },
        ],
      }),
    );
  });

  it("règle un maximum propre à une période, sauf là où des notes sont publiées", async () => {
    const user = userEvent.setup();
    const bareme = {
      id: "b-1",
      grade: { id: "g-1", name: "1re secondaire" },
      section: null,
      subject: null,
      pass_threshold: "50.00",
      maxima_scheme: "custom",
      absence_rule: "exclude",
      remedial_enabled: false,
      remedial_rule: "best",
      remedial_max_percentage: null,
      active: true,
      categories: [
        {
          category_id: "ca-1",
          code: "TJ",
          name: "Travaux journaliers",
          kind: "continuous",
          max_score: "10.00",
          period_maxima: [{ period_id: "p-1", max_score: "15.00" }],
        },
        {
          category_id: "ca-2",
          code: "EXAM",
          name: "Examen",
          kind: "exam",
          max_score: "20.00",
          period_maxima: [],
        },
      ],
      locked: true,
      used_maxima: [{ category_id: "ca-1", period_id: "p-1" }],
      version: 3,
    };
    const appels = simulerApi({
      "GET /assessment/categories": { corps: { items: CATEGORIES } },
      "GET /assessment/schemes": { corps: { items: [bareme] } },
      "GET /academics/structure": { corps: STRUCTURE },
      "GET /academics/subjects": { corps: { items: [] } },
      "GET /academics/years/a-2026": {
        corps: {
          periods: [
            { id: "s-1", name: "Semestre 1", parent_period_id: null },
            { id: "p-1", name: "Période 1", parent_period_id: "s-1" },
            { id: "p-2", name: "Période 2", parent_period_id: "s-1" },
          ],
        },
      },
      "PUT /assessment/schemes/b-1": { corps: bareme },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation?onglet=baremes",
      session: direction,
    });
    expect(
      (
        await screen.findAllByText(
          "Travaux journaliers 10 (Période 1 : 15) · Examen 20",
        )
      ).length,
    ).toBeGreaterThan(0);
    await user.click(
      screen.getAllByRole("button", {
        name: "Actions pour le barème de 1re secondaire",
      })[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Modifier" }));
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier le barème",
    });
    // Un travail journalier se règle par période, un examen au semestre.
    const travaux = within(feuille).getByRole("group", {
      name: "Travaux journaliers",
    });
    expect(within(travaux).getByLabelText(/^Période 1/)).toBeDisabled();
    expect(within(travaux).getByLabelText(/^Période 1/)).toHaveValue("15");
    const examen = within(feuille).getByRole("group", { name: "Examen" });
    expect(within(examen).getAllByRole("textbox")).toHaveLength(1);
    await user.type(within(travaux).getByLabelText(/^Période 2/), "20");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le barème" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
      ).toMatchObject({
        version: 3,
        categories: [
          {
            category_id: "ca-1",
            max_score: "10",
            period_maxima: [
              { period_id: "p-1", max_score: "15" },
              { period_id: "p-2", max_score: "20" },
            ],
          },
          { category_id: "ca-2", max_score: "20", period_maxima: [] },
        ],
      }),
    );
  });

  it("n'efface pas les maxima d'une période quand le calendrier n'a pas pu être lu", async () => {
    const user = userEvent.setup();
    const bareme = {
      id: "b-1",
      grade: { id: "g-1", name: "1re secondaire" },
      section: null,
      subject: null,
      pass_threshold: "50.00",
      maxima_scheme: "custom",
      absence_rule: "exclude",
      remedial_enabled: false,
      remedial_rule: "best",
      remedial_max_percentage: null,
      active: true,
      categories: [
        {
          category_id: "ca-1",
          code: "TJ",
          name: "Travaux journaliers",
          kind: "continuous",
          max_score: "10.00",
          period_maxima: [{ period_id: "p-2", max_score: "20.00" }],
        },
        {
          category_id: "ca-2",
          code: "EXAM",
          name: "Examen",
          kind: "exam",
          max_score: "20.00",
          period_maxima: [],
        },
      ],
      locked: false,
      used_maxima: [],
      version: 3,
    };
    const appels = simulerApi({
      "GET /assessment/categories": { corps: { items: CATEGORIES } },
      "GET /assessment/schemes": { corps: { items: [bareme] } },
      "GET /academics/structure": { corps: STRUCTURE },
      "GET /academics/subjects": { corps: { items: [] } },
      "GET /academics/years/a-2026": {
        statut: 403,
        corps: { code: "FORBIDDEN", message: "Accès refusé." },
      },
      "PUT /assessment/schemes/b-1": { corps: bareme },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation?onglet=baremes",
      session: direction,
    });
    await user.click(
      (
        await screen.findAllByRole("button", {
          name: "Actions pour le barème de 1re secondaire",
        })
      )[0]!,
    );
    await user.click(await screen.findByRole("menuitem", { name: "Modifier" }));
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier le barème",
    });
    const seuil = within(feuille).getByLabelText(/^Seuil de réussite/);
    await user.clear(seuil);
    await user.type(seuil, "55");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le barème" }),
    );
    // Absent, `period_maxima` laisse au serveur ceux qu'il a déjà.
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
      ).toMatchObject({
        pass_threshold: "55",
        categories: [
          { category_id: "ca-1", max_score: "10" },
          { category_id: "ca-2", max_score: "20" },
        ],
      }),
    );
    expect(
      JSON.stringify(
        appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
      ),
    ).not.toContain("period_maxima");
  });

  it("se consulte sans se modifier pour qui n'est pas la direction", async () => {
    simulerApi({
      "GET /assessment/categories": { corps: { items: CATEGORIES } },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation",
      session: { permissions: ["academic.structure.manage"] },
    });
    await screen.findByRole("table", { name: "Catégories d'évaluation" });
    expect(
      screen.queryByRole("button", { name: /Ajouter|Modifier/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText("consultation, seule la direction modifie"),
    ).toBeInTheDocument();
  });

  it("envoie une échelle d'appréciations continue de 0 à 100", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/appreciations": { corps: { items: [], version: 0 } },
      "PUT /assessment/appreciations": {
        corps: { items: [], version: 5 },
      },
    });
    rendreEcran(<EcranNotation />, {
      url: "/configuration/notation?onglet=appreciations",
      session: direction,
    });
    await user.click(
      await screen.findByRole("button", { name: "Définir les appréciations" }),
    );
    const seuil = screen.getByRole("textbox", {
      name: "Seuil de l'appréciation 2, en pour cent",
    });
    await user.clear(seuil);
    await user.type(seuil, "75");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les appréciations" }),
    );
    expect(
      screen.getByText("Ce seuil doit dépasser le précédent."),
    ).toBeInTheDocument();
    await user.clear(seuil);
    await user.type(seuil, "45,5");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les appréciations" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
      ).toMatchObject({
        version: 0,
        items: [
          { min_percentage: "0", max_percentage: "45.5" },
          { min_percentage: "45.5", max_percentage: "70" },
          { min_percentage: "70", max_percentage: "80" },
          { min_percentage: "80", max_percentage: "90" },
          { min_percentage: "90", max_percentage: "100" },
        ],
      }),
    );
  });

  it("contrôle l'ordre et les bornes d'une échelle", () => {
    const erreurs = erreursEchelle([
      { debut: "0", libelle: "Faible" },
      { debut: "120", libelle: "Bien" },
      { debut: "50", libelle: "" },
    ]);
    expect([...erreurs.keys()]).toEqual([1, 2]);
  });
});
