/** Matrice des résultats, statistiques et calcul à la demande. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranResultats } from "@/features/assessment/resultats";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { COURS, DETAIL_COURS, RESULTATS } from "./assessment-jeu";

afterEach(() => vi.unstubAllGlobals());

const base = {
  "GET /assessment/courses": { corps: { items: [COURS] } },
  "GET /assessment/courses/co-1": { corps: DETAIL_COURS },
};
const direction = { permissions: ["grade.read", "grade.update"] };

describe("résultats de classe", () => {
  it("classe les élèves, souligne les échecs et signale les notes manquantes", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...base,
      "GET /assessment/results": { corps: RESULTATS },
    });
    rendreEcran(<EcranResultats />, {
      url: "/enseignement/resultats",
      session: direction,
    });
    const tableau = await screen.findByRole("table", {
      name: /Points de chaque élève par cours/,
    });
    const lignes = within(tableau).getAllByRole("row");
    expect(lignes[1]).toHaveTextContent("Kabila Aline");
    expect(lignes[1]).toHaveTextContent("73,9 %");
    // Une décimale, toujours écrite, comme sur le bulletin.
    expect(
      within(lignes[1]!).getAllByRole("cell").map((c) => c.textContent),
    ).toEqual(["1", "73,9 %", "16,0", "15,0"]);
    // À jour : le calcul reste possible, sans être mis en avant.
    expect(screen.getByRole("button", { name: "Recalculer" })).toBeVisible();
    expect(lignes[2]).toHaveTextContent("Ilunga Chantal");
    expect(lignes[2]).toHaveTextContent("sous le seuil");
    expect(lignes[2]).toHaveTextContent("1 manquante");
    expect(
      within(tableau).getByRole("columnheader", { name: /Informatique \(O\)/ }),
    ).toHaveTextContent("coef. 1,5");
    const parCours = screen.getByRole("table", {
      name: "Statistiques par cours",
    });
    expect(
      within(parCours).getByText("2 à publier", { exact: false }),
    ).toBeInTheDocument();
    // La période ouverte est choisie d'office.
    const lecture = appels.mock.calls.find(
      ([a]) => a.chemin === "/assessment/results",
    )![0];
    expect(lecture.recherche.get("class_id")).toBe("cl-1");
    expect(lecture.recherche.get("period_id")).toBe("p-1");

    await user.click(
      within(tableau).getByRole("button", { name: "Ilunga Chantal" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ilunga Chantal",
    });
    expect(feuille).toHaveTextContent("place 2 sur 2");
    expect(feuille).toHaveTextContent("1 note manquante");
    expect(feuille).toHaveTextContent("Sans résultat");
  });

  it("propose le calcul quand les résultats sont périmés", async () => {
    const user = userEvent.setup();
    let calcule = false;
    const appels = simulerApi({
      ...base,
      "GET /assessment/results": () => ({
        corps: { ...RESULTATS, stale: !calcule },
      }),
      "POST /assessment/results/compute": () => {
        calcule = true;
        return { corps: RESULTATS };
      },
    });
    rendreEcran(<EcranResultats />, { session: direction });
    expect(
      await screen.findByText("Ces résultats ne sont plus à jour."),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Calculer les résultats" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByText("Ces résultats ne sont plus à jour."),
      ).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({ class_id: "cl-1", period_id: "p-1" });
  });

  it("ne montre à un enseignant que ses cours, sans place ni calcul", async () => {
    simulerApi({
      ...base,
      "GET /assessment/results": {
        corps: {
          ...RESULTATS,
          full_class: false,
          ranked_count: null,
          stats: null,
          courses: RESULTATS.courses.slice(0, 1),
          students: RESULTATS.students.map((eleve) => ({
            ...eleve,
            percentage: null,
            weighted_points: null,
            weighted_max: null,
            rank: null,
            results: eleve.results.slice(0, 1),
          })),
        },
      },
    });
    rendreEcran(<EcranResultats />, { session: direction });
    const tableau = await screen.findByRole("table", {
      name: /Points de chaque élève/,
    });
    expect(
      within(tableau).queryByRole("columnheader", { name: "Place" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /alculer/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText(/réservés au titulaire et à la direction/),
    ).toBeInTheDocument();
  });

  it("explique qu'aucune note n'est publiée", async () => {
    simulerApi({
      ...base,
      "GET /assessment/results": {
        corps: {
          ...RESULTATS,
          computed_at: null,
          courses: RESULTATS.courses.map((c) => ({
            ...c,
            published_count: 0,
            pending_count: 1,
          })),
        },
      },
    });
    rendreEcran(<EcranResultats />, { session: direction });
    expect(
      await screen.findByText("Aucune note n'est publiée pour cette période."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/2 évaluations attendent d'être publiées/),
    ).toBeInTheDocument();
  });
});
