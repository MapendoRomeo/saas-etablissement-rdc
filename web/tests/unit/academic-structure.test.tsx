import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranStructure } from "@/features/academic/structure";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { REGLES, STRUCTURE } from "./academic-jeu";

const GESTION = {
  permissions: ["academic.structure.manage", "tenant.settings.update"],
};
const url = "/configuration/structure";

afterEach(() => vi.unstubAllGlobals());

describe("structure pédagogique", () => {
  it("présente les cycles et grades en arbre, avec les sections proposées", async () => {
    simulerApi({
      "GET /academics/structure": { corps: STRUCTURE },
      "GET /academics/class-settings": { corps: REGLES },
    });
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
      "GET /academics/class-settings": { corps: REGLES },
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
      "GET /academics/class-settings": { corps: REGLES },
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
      "GET /academics/class-settings": { corps: REGLES },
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

  it("déplace un grade vers un autre cycle de son niveau", async () => {
    const user = userEvent.setup();
    const [primaire, secondaire] = STRUCTURE.levels;
    const moyen = primaire!.cycles[0]!;
    const appels = simulerApi({
      "GET /academics/structure": {
        corps: {
          ...STRUCTURE,
          levels: [
            {
              ...primaire!,
              cycles: [
                moyen,
                { ...moyen, id: "cy-9", code: "TERM", name: "Degré terminal", grades: [] },
                { ...moyen, id: "cy-8", code: "OLD", name: "Ancien degré", active: false, grades: [] },
              ],
            },
            secondaire!,
          ],
        },
      },
      "GET /academics/class-settings": { corps: REGLES },
      "PUT /academics/grades/g-3p": {
        corps: { ...moyen.grades[0]!, cycle_id: "cy-9", version: 2 },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Modifier 3e primaire" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier le grade",
    });
    await user.click(within(feuille).getByLabelText("Cycle"));
    // Un cycle désactivé ne reçoit plus de grade.
    expect(
      (await screen.findAllByRole("option")).map((o) => o.textContent),
    ).toEqual(["Degré moyen", "Degré terminal"]);
    await user.click(screen.getByRole("option", { name: "Degré terminal" }));
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le grade" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "PUT")![0];
    expect(envoi.corps).toMatchObject({ cycle_id: "cy-9", version: 1 });
  });

  it("dit avant d'enregistrer quelles années clôturées montreront le nouveau nom", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /academics/structure": {
        corps: {
          ...STRUCTURE,
          sections: [
            { ...STRUCTURE.sections[0]!, closed_years: ["2025-2026", "2024-2025"] },
          ],
        },
      },
      "GET /academics/class-settings": { corps: REGLES },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    const [modifier] = await screen.findAllByRole("button", {
      name: "Modifier la section Électronique",
    });
    await user.click(modifier!);
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier la section",
    });
    const avis =
      "2 années clôturées montreront aussi ce changement : 2025-2026 et 2024-2025.";
    expect(within(feuille).queryByText(avis)).not.toBeInTheDocument();
    await user.type(within(feuille).getByLabelText("Nom"), " appliquée");
    expect(await within(feuille).findByText(avis)).toBeInTheDocument();
    expect(
      within(feuille).getByText(/^Les bulletins déjà publiés gardent l'ancien nom/),
    ).toBeInTheDocument();
  });

  it("active les niveaux par l'endpoint de l'établissement", async () => {
    const user = userEvent.setup();
    let niveaux: string[] = [];
    const appels = simulerApi({
      "GET /academics/structure": () => ({
        corps: niveaux.length > 0 ? STRUCTURE : { levels: [], sections: [] },
      }),
      "GET /academics/class-settings": { corps: REGLES },
      "GET /tenant/education-levels": () => ({
        corps: { levels: niveaux, version: niveaux.length },
      }),
      "PUT /tenant/education-levels": (appel) => {
        niveaux = (appel.corps as { levels: string[] }).levels;
        return { corps: { levels: niveaux, version: niveaux.length } };
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Choisir les niveaux" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Niveaux d'enseignement",
    });
    const envoyer = await within(feuille).findByRole("button", {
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
    // La version lue part avec la saisie : deux personnes ne s'écrasent pas.
    expect(
      appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
    ).toEqual({ levels: ["primaire"], version: 0 });
    expect(await screen.findByText("3e primaire")).toBeInTheDocument();
  });
});
