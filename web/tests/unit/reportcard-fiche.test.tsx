import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FicheBulletin } from "@/features/reportcard/fiche-bulletin";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { routeur } from "../aide/navigation";
import { MBUYI, bulletin, detail, modele } from "./reportcard-donnees";

function rendre(reponses: ReponsesApi) {
  const appels = simulerApi({
    "GET /report-cards": { corps: { items: [bulletin(), MBUYI] } },
    "GET /report-cards/template": { corps: modele() },
    ...reponses,
  });
  rendreEcran(<FicheBulletin id="b-1" />, {
    url: "/enseignement/bulletins/b-1",
    session: { permissions: ["reportcard.read"] },
  });
  return (methode: string, chemin: string) =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.methode === methode && appel.chemin === chemin);
}

beforeEach(() => vi.clearAllMocks());
afterEach(() => vi.unstubAllGlobals());

describe("fiche d'un bulletin", () => {
  it("reproduit le bulletin figé, avec ses manques et ses arrondis", async () => {
    rendre({ "GET /report-cards/b-1": { corps: detail({ status: "published" }) } });
    const feuille = await screen.findByRole("article", {
      name: "Bulletin de Kabila Aline, Semestre 1",
    });
    expect(within(feuille).getByText("BULLETIN DE L'ÉLÈVE")).toBeInTheDocument();
    const notes = within(feuille).getByRole("table", {
      name: "Notes, Semestre 1",
    });
    const cellules = (nom: RegExp) =>
      within(
        within(notes).getByRole("rowheader", { name: nom }).closest("tr")!,
      )
        .getAllByRole("cell")
        .map((cellule) => cellule.textContent);
    expect(cellules(/Mathématiques/)).toEqual([
      "30", "8,0", "14,2", "22,2/30", "73,9", "2", "44,3", "60,0",
    ]);
    // Cours optionnel sans note : une ligne, jamais un zéro.
    expect(cellules(/Informatique \(O\)/)).toEqual([
      "—", "—Aucune note", "—Aucune note", "—", "—", "1,5", "—", "—",
    ]);
    expect(within(feuille).getByText("1re / 2")).toBeInTheDocument();
    expect(
      within(feuille).getByText("3 justifiées, 1 non justifiée, 2 retards"),
    ).toBeInTheDocument();
    expect(within(feuille).queryByText("BROUILLON")).not.toBeInTheDocument();
    // En simple lecture : ni étape suivante, ni menu, ni saisie.
    expect(
      screen.queryByRole("button", { name: /Relu|Publier|Autres opérations/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Conduite et application" }),
    ).not.toBeInTheDocument();
  });

  it("marque un brouillon et enchaîne sur le bulletin suivant à relire", async () => {
    const user = userEvent.setup();
    const appels = rendre({
      "GET /report-cards/b-1": { corps: detail({}, { review: true }) },
      "POST /report-cards/review": { corps: { reviewed: 1 } },
    });
    expect(await screen.findByText("BROUILLON")).toBeInTheDocument();
    expect(await screen.findByText("1 sur 2")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Mbuyi Benoît" })).toHaveAttribute(
      "href",
      "/enseignement/bulletins/b-2",
    );
    await user.click(
      screen.getByRole("button", { name: "Relu, passer au suivant" }),
    );
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/enseignement/bulletins/b-2"),
    );
    expect(appels("POST", "/report-cards/review")[0]!.corps).toEqual({
      ids: ["b-1"],
    });
  });

  it("enregistre la conduite avec la version lue et montre les refus", async () => {
    const user = userEvent.setup();
    const echelle = [
      { code: "B", label: "Bonne" },
      { code: "TB", label: "Très bonne" },
    ];
    const appels = rendre({
      "GET /report-cards/b-1": { corps: detail({}, { appraise: true }) },
      "GET /report-cards/template": {
        corps: modele({
          settings: { ...modele().settings, conduct_scale: echelle },
        }),
      },
      "PUT /report-cards/b-1/appraisal": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cet élément a été modifié entre-temps.",
          details: [],
          request_id: "req_9",
        },
      },
    });
    await user.click(await screen.findByRole("combobox", { name: /^Conduite/ }));
    await user.click(await screen.findByRole("option", { name: "B · Bonne" }));
    const application = screen.getByRole("textbox", { name: /^Application/ });
    await user.type(application, "Assidue");
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    expect(
      await screen.findByText("Cet élément a été modifié entre-temps."),
    ).toBeInTheDocument();
    expect(appels("PUT", "/report-cards/b-1/appraisal")[0]!.corps).toEqual({
      conduct: "B",
      application: "Assidue",
      version: 3,
    });
    expect(application).toHaveValue("Assidue");
  });

  it("passe au bulletin voisin avec les flèches, hors saisie", async () => {
    const user = userEvent.setup();
    rendre({
      "GET /report-cards/b-1": { corps: detail({}, { appraise: true }) },
    });
    const conduite = await screen.findByRole("textbox", { name: /^Conduite/ });
    expect(await screen.findByText("1 sur 2")).toBeInTheDocument();
    await user.click(conduite);
    await user.keyboard("{ArrowRight}");
    expect(routeur.push).not.toHaveBeenCalled();
    conduite.blur();
    await user.keyboard("{ArrowLeft}{ArrowRight}");
    expect(routeur.push.mock.calls).toEqual([["/enseignement/bulletins/b-2"]]);
  });

  it("enregistre la conduite saisie avant de passer au bulletin suivant", async () => {
    const user = userEvent.setup();
    let version = 3;
    const appels = rendre({
      "GET /report-cards/b-1": () => ({
        corps: detail({ version }, { appraise: true, review: true }),
      }),
      "PUT /report-cards/b-1/appraisal": () => {
        version = 4;
        return { corps: detail({ version }) };
      },
      "POST /report-cards/review": { corps: { reviewed: 1 } },
    });
    await user.type(
      await screen.findByRole("textbox", { name: /^Conduite/ }),
      "Bonne",
    );
    expect(await screen.findByText("1 sur 2")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Relu, passer au suivant" }),
    );
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/enseignement/bulletins/b-2"),
    );
    expect(appels("PUT", "/report-cards/b-1/appraisal")[0]!.corps).toEqual({
      conduct: "Bonne",
      application: null,
      version: 3,
    });
    expect(appels("POST", "/report-cards/review")).toHaveLength(1);
  });

  it("ne marque pas comme relu un bulletin dont la conduite est refusée", async () => {
    const user = userEvent.setup();
    const appels = rendre({
      "GET /report-cards/b-1": {
        corps: detail({}, { appraise: true, review: true }),
      },
      "PUT /report-cards/b-1/appraisal": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cet élément a été modifié entre-temps.",
          details: [],
        },
      },
    });
    const conduite = await screen.findByRole("textbox", { name: /^Conduite/ });
    await user.type(conduite, "Bonne");
    await user.click(screen.getByRole("button", { name: /^(Relu|Marquer)/ }));
    expect(
      await screen.findByText("Cet élément a été modifié entre-temps."),
    ).toBeInTheDocument();
    expect(appels("POST", "/report-cards/review")).toHaveLength(0);
    expect(conduite).toHaveValue("Bonne");
  });

  it("ne publie pas une conduite encore à enregistrer", async () => {
    const user = userEvent.setup();
    rendre({
      "GET /report-cards/b-1": {
        corps: detail({ status: "reviewed" }, { appraise: true, publish: true }),
      },
    });
    await user.type(
      await screen.findByRole("textbox", { name: /^Application/ }),
      "Assidue",
    );
    await user.click(screen.getByRole("button", { name: "Publier" }));
    expect(
      screen.getByText(/Cette saisie n'est pas encore sur le bulletin/),
    ).toBeVisible();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Enregistrer" })).toHaveFocus();
  });

  it("exige un motif pour un avenant puis ouvre la nouvelle version", async () => {
    const user = userEvent.setup();
    const appels = rendre({
      "GET /report-cards/b-1": {
        corps: detail({ status: "published" }, { amend: true }),
      },
      "POST /report-cards/b-1/amend": {
        statut: 201,
        corps: detail({ id: "b-9", revision: 2 }),
      },
    });
    await user.click(
      await screen.findByRole("button", {
        name: "Autres opérations sur le bulletin",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Corriger par un avenant" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Corriger par un avenant",
    });
    const envoyer = within(feuille).getByRole("button", {
      name: "Créer l'avenant",
    });
    await user.click(envoyer);
    const motif = within(feuille).getByLabelText(/Motif de la correction/);
    await waitFor(() => expect(motif).toBeInvalid());
    expect(appels("POST", "/report-cards/b-1/amend")).toHaveLength(0);
    await user.type(motif, "Examen recompté");
    await user.click(envoyer);
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/enseignement/bulletins/b-9"),
    );
  });

  it("confirme la publication d'un bulletin incomplet en le disant", async () => {
    const user = userEvent.setup();
    const appels = rendre({
      "GET /report-cards/b-1": {
        corps: detail({ status: "reviewed", missing_marks: 1 }, { publish: true }),
      },
      "POST /report-cards/publish": {
        corps: { published: 1, notified_accounts: 2 },
      },
    });
    await user.click(await screen.findByRole("button", { name: "Publier" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("Attention : 1 note manquante");
    await user.click(within(dialogue).getByRole("button", { name: "Publier" }));
    await waitFor(() =>
      expect(appels("POST", "/report-cards/publish")[0]!.corps).toEqual({
        ids: ["b-1"],
        accept_incomplete: true,
      }),
    );
  });

  it("signale un contenu altéré et une version remplacée", async () => {
    rendre({
      "GET /report-cards/b-1": {
        corps: detail({ status: "amended", published_id: "b-9" }),
      },
    });
    expect(
      await screen.findByRole("link", { name: "Voir la version publiée" }),
    ).toHaveAttribute("href", "/enseignement/bulletins/b-9");
    expect(screen.getByText("REMPLACÉ")).toBeInTheDocument();
  });

  it("dit qu'un bulletin inconnu ou non publié n'est pas accessible", async () => {
    rendre({
      "GET /report-cards/b-1": {
        statut: 404,
        corps: {
          code: "NOT_FOUND",
          message: "Bulletin introuvable.",
          details: [],
          request_id: "req_1",
        },
      },
    });
    expect(
      await screen.findByText("Ce bulletin n'existe pas ou n'est pas publié."),
    ).toBeInTheDocument();
  });
});
