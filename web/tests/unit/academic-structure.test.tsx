import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranStructure } from "@/features/academic/structure";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { STRUCTURE } from "./academic-jeu";

const GESTION = {
  permissions: ["academic.structure.manage", "tenant.settings.update"],
};
const url = "/configuration/structure";

afterEach(() => vi.unstubAllGlobals());

describe("structure pédagogique", () => {
  it("présente les cycles et grades en arbre, avec les sections proposées", async () => {
    simulerApi({ "GET /academics/structure": { corps: STRUCTURE } });
    rendreEcran(<EcranStructure />, { url, session: GESTION });

    const humanites = await screen.findByRole("list", { name: "Humanités" });
    expect(within(humanites).getByText("1re humanités")).toBeInTheDocument();
    expect(
      within(humanites).getByText("Section exigée : Électronique · 2 classes"),
    ).toBeInTheDocument();
    const sections = screen.getByRole("table", {
      name: "Sections du secondaire",
    });
    expect(within(sections).getByText("Électronique")).toBeInTheDocument();
    expect(screen.getByText("2 grades")).toBeInTheDocument();
  });

  it("n'offre aucune modification en lecture seule", async () => {
    simulerApi({ "GET /academics/structure": { corps: STRUCTURE } });
    rendreEcran(<EcranStructure />, {
      url,
      session: { permissions: ["academic.class.read"] },
    });
    await screen.findByRole("list", { name: "Humanités" });
    expect(screen.queryByRole("button", { name: /Modifier/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Ajouter/ })).toBeNull();
  });

  it("part de la structure usuelle quand un niveau est vide", async () => {
    const user = userEvent.setup();
    const vide = {
      levels: [{ ...STRUCTURE.levels[0]!, cycles: [] }],
      sections: [],
    };
    let initialisee = false;
    const appels = simulerApi({
      "GET /academics/structure": () => ({
        corps: initialisee ? STRUCTURE : vide,
      }),
      "POST /academics/structure/initialize": () => {
        initialisee = true;
        return { corps: { ...STRUCTURE, created: { cycles: 3, grades: 6 } } };
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", {
        name: "Partir de la structure usuelle",
      }),
    );
    expect(await screen.findByText("3e primaire")).toBeInTheDocument();
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({ levels: ["primaire"] });
  });

  it("modifie un grade avec sa version et ses sections", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /academics/structure": { corps: STRUCTURE },
      "PUT /academics/grades/g-1h": {
        statut: 409,
        corps: {
          code: "SECTION_IN_USE",
          message:
            "La section Électronique a encore 2 classe(s) en 1re humanités.",
          details: [],
        },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Modifier 1re humanités" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier le grade",
    });
    expect(within(feuille).getByLabelText("Nom")).toHaveValue("1re humanités");
    await user.click(
      within(feuille).getByRole("checkbox", { name: "Électronique" }),
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le grade" }),
    );
    // Le refus de l'API reste dans la feuille, la saisie aussi.
    expect(
      await within(feuille).findByText(/a encore 2 classe\(s\)/),
    ).toBeInTheDocument();
    const envoi = appels.mock.calls.find(([a]) => a.methode === "PUT")![0];
    expect(envoi.corps).toMatchObject({
      name: "1re humanités",
      code: "1H",
      section_ids: [],
      cycle_id: "cy-2",
      version: 3,
    });
  });

  it("repart de la version actuelle quand un autre a enregistré entre-temps", async () => {
    const user = userEvent.setup();
    let relu = false;
    const [primaire, secondaire] = STRUCTURE.levels;
    const cycle = primaire!.cycles[0]!;
    const renommee = {
      ...STRUCTURE,
      levels: [
        {
          ...primaire!,
          cycles: [
            {
              ...cycle,
              grades: [
                { ...cycle.grades[0]!, name: "Troisième primaire", version: 2 },
              ],
            },
          ],
        },
        secondaire!,
      ],
    };
    simulerApi({
      "GET /academics/structure": () => ({ corps: relu ? renommee : STRUCTURE }),
      "PUT /academics/grades/g-3p": () => {
        relu = true;
        return {
          statut: 409,
          corps: {
            code: "VERSION_CONFLICT",
            message: "Cet élément a été modifié entre-temps.",
            details: [],
          },
        };
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Modifier 3e primaire" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.type(within(feuille).getByLabelText("Nom"), " A");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le grade" }),
    );
    const charger = await within(feuille).findByRole("button", {
      name: "Charger la version actuelle",
    });
    expect(within(feuille).getByLabelText("Nom")).toHaveValue("3e primaire A");
    await user.click(charger);
    await waitFor(() =>
      expect(within(feuille).getByLabelText("Nom")).toHaveValue(
        "Troisième primaire",
      ),
    );
  });

  it("active les niveaux par l'endpoint de l'établissement", async () => {
    const user = userEvent.setup();
    let niveaux: string[] = [];
    const appels = simulerApi({
      "GET /academics/structure": () => ({
        corps: niveaux.length > 0 ? STRUCTURE : { levels: [], sections: [] },
      }),
      "PUT /tenant/education-levels": (appel) => {
        niveaux = (appel.corps as { levels: string[] }).levels;
        return { corps: { levels: niveaux } };
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Choisir les niveaux" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Niveaux d'enseignement",
    });
    const envoyer = within(feuille).getByRole("button", {
      name: "Enregistrer les niveaux",
    });
    await user.click(envoyer);
    expect(
      (await within(feuille).findAllByText("Gardez au moins un niveau."))
        .length,
    ).toBeGreaterThan(0);
    expect(appels.mock.calls.some(([a]) => a.methode === "PUT")).toBe(false);
    await user.click(
      within(feuille).getByRole("checkbox", { name: "Primaire" }),
    );
    await user.click(envoyer);
    await waitFor(() => expect(niveaux).toEqual(["primaire"]));
    expect(await screen.findByText("3e primaire")).toBeInTheDocument();
  });
});
