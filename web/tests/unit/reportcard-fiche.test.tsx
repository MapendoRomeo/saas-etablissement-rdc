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

  it("montre l'appréciation de chaque cours et les résultats de la classe", async () => {
    const { snapshot } = detail({ status: "published" });
    const bloc = snapshot.blocks[0]!;
    const maths = bloc.subjects[0]!;
    rendre({
      "GET /report-cards/b-1": {
        corps: detail({
          status: "published",
          snapshot: {
            ...snapshot,
            statistics: { average: "67.525", minimum: "61.2", maximum: "73.85" },
            verification_code: "0f8fad5b-d9cb-469f-a165-70867728950e",
            blocks: [
              {
                ...bloc,
                subjects: [
                  {
                    ...maths,
                    result: { ...maths.result!, appreciation: "Bien" },
                  },
                  bloc.subjects[1]!,
                ],
              },
            ],
          },
        } as Parameters<typeof detail>[0]),
      },
    });
    const classe = await screen.findByRole("region", {
      name: "Résultats de la classe",
    });
    expect(classe).toHaveTextContent("Moyenne67,5 %");
    expect(classe).toHaveTextContent("Le plus haut73,9 %");
    expect(classe).toHaveTextContent("Le plus bas61,2 %");
    const cours = screen.getByRole("region", { name: "Appréciation par cours" });
    expect(cours).toHaveTextContent("MathématiquesBien");
    expect(cours).toHaveTextContent("Informatique—");
    expect(
      screen.getByRole("link", { name: "la page de vérification" }),
    ).toHaveAttribute("href", "/verifier/0f8fad5bd9cb469fa16570867728950e");
  });

  it("montre la photo de l'élève quand le modèle l'imprime", async () => {
    const { snapshot } = detail({ status: "published" });
    const publier = (student_photo?: boolean) => {
      const appels = simulerApi({
        "GET /report-cards": { corps: { items: [] } },
        "GET /report-cards/b-1": {
          corps: detail({
            status: "published",
            snapshot: { ...snapshot, student_photo },
          } as Parameters<typeof detail>[0]),
        },
        "GET /students/photos": {
          corps: { items: [{ student_id: "e-1", photo_version: "ab12" }] },
        },
      });
      const { container, unmount } = rendreEcran(<FicheBulletin id="b-1" />, {
        url: "/enseignement/bulletins/b-1",
        session: { permissions: ["reportcard.read", "student.read"] },
      });
      return { appels, container, unmount };
    };
    const avec = publier(true);
    await waitFor(() =>
      expect(avec.container.querySelector("article img")).toHaveAttribute(
        "src",
        expect.stringContaining("/students/e-1/photo?v=ab12"),
      ),
    );
    avec.unmount();
    const sans = publier();
    await screen.findByRole("article");
    expect(sans.container.querySelector("article img")).toBeNull();
    expect(
      sans.appels.mock.calls.some(([a]) => a.chemin === "/students/photos"),
      "rien n'est demandé pour rien",
    ).toBe(false);
  });

  it("donne les maxima généraux et les totaux de l'année, comme au PDF", async () => {
    const { snapshot } = detail({ status: "published" });
    const [bloc] = snapshot.blocks;
    const annuel = {
      ...snapshot,
      type: "annual" as const,
      period: null,
      blocks: [
        bloc!,
        {
          ...bloc!,
          period: { id: "s-2", name: "Semestre 2" },
          total: { points: "50", max: "60", percentage: "83.3333" },
        },
      ],
      result: {
        ...snapshot.result,
        points: "94.31",
        max: "120",
        percentage: "78.5917",
      },
      annual: {
        rule: "annual_weighted_percentage" as const,
        semesters: [
          { period_id: "s-1", name: "Semestre 1", percentage: "73.85" },
          { period_id: "s-2", name: "Semestre 2", percentage: "83.3333" },
        ],
      },
      signatures: [
        { title: "Le Préfet", name: null, dated: true, image_id: "im-1" },
        { title: "Sceau de l'établissement", name: null },
      ],
    };
    const publier = (contenu: typeof annuel & { template_checksum?: string }) =>
      rendre({
        "GET /report-cards/b-1": {
          corps: detail({
            status: "published",
            snapshot: contenu,
          } as Parameters<typeof detail>[0]),
        },
      });
    publier({ ...annuel, template_checksum: "f".repeat(64) });
    const totaux = await screen.findByRole("table", {
      name: "Totaux de l'année",
    });
    const ligne = (nom: string) =>
      within(
        within(totaux).getByRole("rowheader", { name: nom }).closest("tr")!,
      )
        .getAllByRole("cell")
        .map((cellule) => cellule.textContent);
    expect(ligne("Total des points pondérés")).toEqual(["44,3", "50,0", "94,3"]);
    expect(ligne("Maxima généraux")).toEqual(["60,0", "60,0", "120,0"]);
    expect(ligne("Pourcentage")).toEqual(["73,9 %", "83,3 %", "78,6 %"]);
    // Signé à la publication, ce jour-là ; le sceau n'a pas de date.
    expect(screen.getByText(/^Date :/)).toHaveTextContent("Date : 20/12/2026");
  });

  it("signale un contenu altéré et une version remplacée", async () => {
    rendre({
      "GET /report-cards/b-1": {
        corps: detail({
          status: "amended",
          published_id: "b-9",
          snapshot: {
            ...detail().snapshot,
            signatures: [
              { title: "Le Préfet", name: "Mbuyi", image_id: "im-1", dated: true },
            ],
            issued_on: "2026-12-20",
          },
        }),
      },
    });
    expect(
      await screen.findByRole("link", { name: "Voir la version publiée" }),
    ).toHaveAttribute("href", "/enseignement/bulletins/b-9");
    expect(screen.getByText("REMPLACÉ")).toBeInTheDocument();
    // Signé le jour de sa publication, comme sur le papier déjà remis.
    expect(screen.getByText(/^Date :/)).toHaveTextContent("Date : 20/12/2026");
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
