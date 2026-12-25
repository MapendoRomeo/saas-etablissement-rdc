/** Grille des frais, formulaire et répartition des échéances (US-13-01). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranConfigurationFinances } from "@/features/finance/configuration";
import { ModifierFrais, NouveauFrais } from "@/features/finance/formulaire-frais";
import { GrilleFrais } from "@/features/finance/grille-frais";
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
    { grade: { id: "g-1", name: "1re secondaire" }, section: null, student_category: null, campus: null },
  ],
  installments: [
    { sequence: 1, label: "1re tranche", due_date: "2026-10-15", amount_minor: 6_001 },
    { sequence: 2, label: "2e tranche", due_date: "2027-02-15", amount_minor: 4_000 },
  ],
  invoiced_count: 3,
};
const REFERENTIELS: ReponsesApi = {
  "GET /academics/structure": {
    corps: {
      levels: [
        {
          cycles: [{ grades: [{ id: "g-1", name: "1re secondaire", active: true }] }],
        },
      ],
      sections: [{ id: "s-1", name: "Électronique", active: true }],
    },
  },
  "GET /students/categories": { corps: { items: [] } },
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
    expect(onglets()).toEqual(["Frais", "Catégories d'élèves", "Encaissement"]);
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
