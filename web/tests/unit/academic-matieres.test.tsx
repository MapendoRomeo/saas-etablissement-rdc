import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranMatieres } from "@/features/academic/matieres";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { MATIERES, STRUCTURE, matiere, offre } from "./academic-jeu";

const GESTION = { permissions: ["academic.subject.manage"] };
const OFFRE_URL =
  "/configuration/matieres?onglet=offres&grade=g-1h&section=s-elec";

afterEach(() => vi.unstubAllGlobals());

describe("matières", () => {
  it("enchaîne la création de matières sans refermer la feuille", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /academics/subjects": { corps: { items: MATIERES } },
      "POST /academics/subjects": {
        statut: 201,
        corps: matiere("m-phy", "PHY", "Physique"),
      },
    });
    rendreEcran(<EcranMatieres />, {
      url: "/configuration/matieres",
      session: GESTION,
    });
    await screen.findByRole("table", { name: "Matières de l'établissement" });
    await user.click(screen.getByRole("button", { name: "Ajouter une matière" }));
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter une matière",
    });
    await user.type(within(feuille).getByLabelText("Nom"), "Physique");
    await user.type(within(feuille).getByLabelText("Code"), "phy");
    await user.type(within(feuille).getByLabelText(/Coefficient/), "2,5");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer et continuer" }),
    );
    await waitFor(() =>
      expect(within(feuille).getByLabelText("Nom")).toHaveValue(""),
    );
    expect(within(feuille).getByLabelText("Nom")).toHaveFocus();
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      name: "Physique",
      code: "PHY",
      default_coefficient: "2.5",
      weekly_hours: null,
    });
  });
});

describe("liste des matières", () => {
  it("se trie par ses colonnes, et prévient des années clôturées", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /academics/subjects": {
        corps: {
          items: [
            ...MATIERES,
            matiere("m-latin", "LAT", "Latin", { closed_years: ["2025-2026"] }),
          ],
        },
      },
    });
    rendreEcran(<EcranMatieres />, {
      url: "/configuration/matieres",
      session: GESTION,
    });
    const tableau = await screen.findByRole("table", {
      name: "Matières de l'établissement",
    });
    await user.click(
      within(tableau).getByRole("button", { name: "Coefficient proposé" }),
    );
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toBe(
        "default_coefficient",
      ),
    );
    // Toujours à l'écran pendant que l'API trie.
    await user.click(within(tableau).getByRole("button", { name: "Latin" }));
    const feuille = await screen.findByRole("dialog");
    // Un coefficient ne se lit pas dans une année passée ; un nom, si.
    const coefficient = within(feuille).getByLabelText(/Coefficient/);
    await user.clear(coefficient);
    await user.type(coefficient, "3");
    const avis = "L'année 2025-2026, clôturée, montrera aussi ce changement.";
    expect(within(feuille).queryByText(avis)).not.toBeInTheDocument();
    await user.type(within(feuille).getByLabelText("Nom"), " et grec");
    expect(await within(feuille).findByText(avis)).toBeInTheDocument();
  });
});

describe("offre d'un grade", () => {
  const reponses = {
    "GET /academics/structure": { corps: STRUCTURE },
    "GET /academics/subjects": { corps: { items: MATIERES } },
    "GET /academics/offerings": {
      corps: {
        items: [
          offre("o-math", "m-math", "2.00"),
          offre("o-fr", "m-fr", "4.00", null),
        ],
      },
    },
  };
  const coefficient = (nom: string) =>
    screen.findByRole("textbox", { name: new RegExp(`^Coefficient de ${nom}`) });

  it("montre l'offre de la section et rappelle le tronc commun", async () => {
    simulerApi(reponses);
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    expect(await coefficient("Mathématiques")).toHaveValue("2");
    const francais = await coefficient("Français");
    expect(francais).toHaveValue("");
    expect(francais).toHaveAttribute("placeholder", "4");
    expect(francais).toHaveAccessibleName(
      "Coefficient de Français, tronc commun 4",
    );
    expect(screen.getByText("2 matières au programme")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Enregistrer l'offre" }),
    ).toBeDisabled();
  });

  it("se saisit au clavier et s'enregistre en une fois", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...reponses,
      "PUT /academics/offerings": {
        corps: { items: [], removed: 0, deactivated: 0, courses_added: 2 },
      },
    });
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    await user.click(await coefficient("Français"));
    await user.keyboard("3{Enter}");
    expect(await coefficient("Mathématiques")).toHaveFocus();
    await user.keyboard("5,5{Enter}1{Shift>}{Enter}{/Shift}");
    expect(await coefficient("Mathématiques")).toHaveFocus();
    await user.tab();
    await user.keyboard("6");
    expect(
      screen.getByText(/3 modifications non enregistrées/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Enregistrer l'offre" }),
    );
    await waitFor(() =>
      expect(appels.mock.calls.some(([a]) => a.methode === "PUT")).toBe(true),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "PUT")![0];
    expect(envoi.corps).toEqual({
      academic_year_id: "a-2026",
      grade_id: "g-1h",
      section_id: "s-elec",
      items: [
        { subject_id: "m-fr", coefficient: "3", weekly_hours: null },
        { subject_id: "m-math", coefficient: "5.5", weekly_hours: "6" },
        { subject_id: "m-mus", coefficient: "1", weekly_hours: null },
      ],
      // Seules les offres de la section sont remplacées.
      versions: { "o-math": 1 },
      apply_to_classes: true,
    });
  });

  it("colle une colonne copiée d'un tableur et signale les valeurs refusées", async () => {
    const user = userEvent.setup();
    const appels = simulerApi(reponses);
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    await user.click(await coefficient("Français"));
    await user.paste("3\t5\n0\t2\nabc");
    expect(await coefficient("Français")).toHaveValue("3");
    expect(
      screen.getByRole("textbox", { name: /^Heures .* de Français/ }),
    ).toHaveValue("5");
    expect(await coefficient("Mathématiques")).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    await user.click(
      screen.getByRole("button", { name: "Enregistrer l'offre" }),
    );
    expect(
      screen.getByText("Corrigez les lignes signalées avant d'enregistrer."),
    ).toBeInTheDocument();
    expect(appels.mock.calls.some(([a]) => a.methode === "PUT")).toBe(false);
  });

  it("copie l'offre d'un autre grade sans l'enregistrer", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...reponses,
      "GET /academics/offerings": {
        corps: {
          items: [
            offre("o-math", "m-math", "2.00"),
            { ...offre("o-mus", "m-mus", "1.50", null), grade_id: "g-3p" },
          ],
        },
      },
    });
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    await coefficient("Musique");
    await user.click(
      screen.getByRole("combobox", { name: "Remplir la grille depuis" }),
    );
    await user.click(await screen.findByRole("option", { name: "3e primaire" }));
    expect(await coefficient("Musique")).toHaveValue("1,5");
    expect(await coefficient("Mathématiques")).toHaveValue("");
    expect(
      screen.getByText(/2 modifications non enregistrées/),
    ).toBeInTheDocument();
    expect(appels.mock.calls.some(([a]) => a.methode === "PUT")).toBe(false);
  });

  it("garde la saisie sur une version périmée et repart de la nouvelle", async () => {
    const user = userEvent.setup();
    let version = 1;
    const appels = simulerApi({
      ...reponses,
      "GET /academics/offerings": () => ({
        corps: {
          items: [
            {
              ...offre("o-math", "m-math", version === 1 ? "2.00" : "6.00"),
              version,
            },
          ],
        },
      }),
      "PUT /academics/offerings": () => {
        if (version === 2) {
          return {
            corps: { items: [], removed: 0, deactivated: 0, courses_added: 0 },
          };
        }
        version = 2;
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
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    await user.click(await coefficient("Musique"));
    await user.keyboard("1");
    const bouton = screen.getByRole("button", { name: "Enregistrer l'offre" });
    await user.click(bouton);
    expect(
      await screen.findByText(
        "Cette offre a été modifiée entre-temps par quelqu'un d'autre.",
      ),
    ).toBeInTheDocument();
    // La valeur de l'autre utilisateur apparaît, la saisie reste.
    await waitFor(async () =>
      expect(await coefficient("Mathématiques")).toHaveValue("6"),
    );
    expect(await coefficient("Musique")).toHaveValue("1");

    await user.click(bouton);
    await waitFor(() =>
      expect(
        appels.mock.calls.filter(([a]) => a.methode === "PUT"),
      ).toHaveLength(2),
    );
    const envoi = appels.mock.calls
      .filter(([a]) => a.methode === "PUT")
      .at(-1)![0];
    expect(envoi.corps).toMatchObject({
      versions: { "o-math": 2 },
      items: [
        { subject_id: "m-math", coefficient: "6", weekly_hours: "4" },
        { subject_id: "m-mus", coefficient: "1", weekly_hours: null },
      ],
    });
  });

  it("demande confirmation avant de changer de grade avec une saisie en attente", async () => {
    const user = userEvent.setup();
    simulerApi(reponses);
    rendreEcran(<EcranMatieres />, { url: OFFRE_URL, session: GESTION });
    await user.click(await coefficient("Musique"));
    await user.keyboard("1");
    await user.click(screen.getByRole("combobox", { name: "Grade" }));
    await user.click(await screen.findByRole("option", { name: "3e primaire" }));
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Continuer la saisie" }),
    );
    expect(await coefficient("Musique")).toHaveValue("1");
    expect(window.location.search).toContain("grade=g-1h");
    // La saisie survit aussi à un aller-retour entre les onglets.
    await user.click(screen.getByRole("tab", { name: "Matières" }));
    await screen.findByRole("table", { name: "Matières de l'établissement" });
    await user.click(screen.getByRole("tab", { name: "Offre par grade" }));
    expect(await coefficient("Musique")).toHaveValue("1");
  });
});
