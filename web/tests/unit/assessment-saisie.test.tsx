/** Grille de saisie : clavier, bornes, enregistrement sans perte, conflits. */

import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranEvaluation } from "@/features/assessment/evaluation";
import { interpreterFrappe } from "@/features/assessment/grille-saisie";
import { lireSaisie } from "@/features/assessment/outils";
import { DELAI_ENREGISTREMENT_MS } from "@/features/assessment/saisie-notes";
import type { GrilleApi, LigneEnvoi } from "@/features/assessment/types";
import { rendreEcran, simulerApi, type AppelRecu } from "../aide/ecran";
import { EVALUATION, grille, note } from "./assessment-jeu";

const CHEMIN = "/assessment/evaluations/ev-1/marks";
const enseignant = { permissions: ["grade.update", "grade.create", "exam.update"] };

/** L'API simulée enregistre et renvoie les lignes reçues. */
function apiQuiEnregistre(depart: GrilleApi = grille()) {
  let courante = depart;
  const put = vi.fn((appel: AppelRecu) => {
    const { marks } = appel.corps as { marks: LigneEnvoi[] };
    const results = marks.map((ligne) => ({
      enrollment_id: ligne.enrollment_id,
      status: "applied" as const,
      mark: {
        mark_id: `n-${ligne.enrollment_id}`,
        enrollment_id: ligne.enrollment_id,
        score: ligne.score,
        is_absent: ligne.is_absent,
        comment: ligne.comment ?? null,
        status: "draft",
        version: (ligne.version ?? 0) + 1,
      },
    }));
    courante = { ...courante, results, conflict_count: 0 };
    return { corps: courante };
  });
  return {
    put,
    reponses: {
      [`GET ${CHEMIN}`]: { corps: depart },
      [`PUT ${CHEMIN}`]: put,
    },
  };
}

const envois = (put: ReturnType<typeof vi.fn>) =>
  put.mock.calls.map(
    ([appel]) => ((appel as AppelRecu).corps as { marks: LigneEnvoi[] }).marks,
  );

/** Ce que l'API a finalement de chaque élève : sur une machine lente, une note part
    parfois au milieu de la frappe, puis repart entière. */
const derniers = (put: ReturnType<typeof vi.fn>) => [
  ...new Map(
    envois(put)
      .flat()
      .map((envoi) => [envoi.enrollment_id, envoi]),
  ).values(),
];

const cellule = (nom: string) =>
  screen.getByRole("textbox", { name: `Note de ${nom} sur 20` });
const ligne = (nom: string) => cellule(nom).closest("tr")!;
const commentaire = (nom: string) =>
  screen.getByRole("textbox", { name: `Commentaire pour ${nom}` });

beforeEach(() => window.localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

describe("lecture d'une cellule", () => {
  it("distingue note, absence, vide et saisie invalide", () => {
    expect(lireSaisie("16,5", 20)).toEqual({ type: "note", valeur: "16.5" });
    expect(lireSaisie(" 0 ", 20)).toEqual({ type: "note", valeur: "0" });
    expect(lireSaisie("a", 20)).toEqual({ type: "absent" });
    expect(lireSaisie("Abs", 20)).toEqual({ type: "absent" });
    expect(lireSaisie("", 20)).toEqual({ type: "vide" });
    for (const invalide of ["20,5", "-1", "12,345", "douze"]) {
      expect(lireSaisie(invalide, 20).type, invalide).toBe("invalide");
    }
  });

  it("transforme « a » en absence et un chiffre remplace l'absence", () => {
    expect(interpreterFrappe("", "a")).toBe("Abs");
    expect(interpreterFrappe("12", "A")).toBe("Abs");
    expect(interpreterFrappe("Abs", "Abs1")).toBe("1");
    expect(interpreterFrappe("Abs", "Ab")).toBe("");
    expect(interpreterFrappe("1", "12")).toBe("12");
  });
});

describe("grille de saisie", () => {
  it("se parcourt au clavier et enregistre seule les lignes modifiées", async () => {
    const user = userEvent.setup();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });

    await user.click(
      await screen.findByRole("textbox", { name: /^Note de Ilunga/ }),
    );
    expect(cellule("Ilunga Chantal")).toHaveValue("12,5");
    await user.keyboard("{Enter}");
    expect(cellule("Kabila Aline")).toHaveFocus();
    await user.keyboard("16,5{Enter}");
    expect(cellule("Mbuyi Benoît")).toHaveFocus();
    await user.keyboard("a");
    expect(cellule("Mbuyi Benoît")).toHaveValue("Abs");
    await user.keyboard("{Shift>}{Enter}{/Shift}");
    expect(cellule("Kabila Aline")).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(cellule("Ilunga Chantal")).toHaveFocus();
    // Entrée et les flèches vont de note en note ; Tab passe par le commentaire.
    await user.tab();
    expect(commentaire("Ilunga Chantal")).toHaveFocus();

    await waitFor(
      () =>
        expect(derniers(api.put)).toMatchObject([
          { enrollment_id: "in-2", score: "16.5", is_absent: false },
          { enrollment_id: "in-3", score: null, is_absent: true },
        ]),
      { timeout: DELAI_ENREGISTREMENT_MS + 10_000 },
    );
    await waitFor(() =>
      expect(within(ligne("Kabila Aline")).getAllByText("Enregistrée").length)
        .toBeGreaterThan(0),
    );
    expect(
      await screen.findByText(/3 sur 3 · Enregistré à/),
    ).toBeInTheDocument();
    // Une ligne inchangée n'est jamais renvoyée.
    expect(envois(api.put).flat().some((l) => l.enrollment_id === "in-1")).toBe(
      false,
    );
  });

  it("signale tout de suite une note hors bornes et ne l'envoie pas", async () => {
    const user = userEvent.setup();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.type(cellule("Kabila Aline"), "21");
    expect(cellule("Kabila Aline")).toHaveAccessibleDescription(
      "La note doit être comprise entre 0 et 20.",
    );
    expect(cellule("Kabila Aline")).toHaveValue("21");
    await user.type(cellule("Mbuyi Benoît"), "9");
    await waitFor(() => expect(api.put).toHaveBeenCalled(), { timeout: 3_000 });
    expect(envois(api.put).flat().map((l) => l.enrollment_id)).toEqual(["in-3"]);
    // Rien d'autre à envoyer : le bouton ramène à la note à corriger.
    expect(
      await screen.findByText(/1 note à corriger · Enregistré à/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Enregistrer maintenant" }),
    );
    expect(cellule("Kabila Aline")).toHaveFocus();
    expect(api.put).toHaveBeenCalledTimes(1);
    // Échap revient à la valeur enregistrée.
    await user.keyboard("{Escape}");
    expect(cellule("Kabila Aline")).toHaveValue("");
  });

  it("écrit toutes les notes de la même façon en quittant la cellule", async () => {
    const user = userEvent.setup();
    simulerApi(apiQuiEnregistre().reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Kabila Aline"));
    await user.keyboard("9.75");
    // Pas pendant la frappe : « 14,0 » peut encore devenir « 14,05 ».
    expect(cellule("Kabila Aline")).toHaveValue("9.75");
    await user.keyboard("{Enter}12,50{Enter}");
    expect(cellule("Kabila Aline")).toHaveValue("9,75");
    await user.tab();
    expect(cellule("Mbuyi Benoît")).toHaveValue("12,5");
  });

  it("note une absence sans clavier, et rend la note si c'était une erreur", async () => {
    const user = userEvent.setup();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    const absente = await screen.findByRole("checkbox", {
      name: "Ilunga Chantal absent",
    });
    expect(absente).not.toBeChecked();
    await user.click(absente);
    expect(cellule("Ilunga Chantal")).toHaveValue("Abs");
    await waitFor(() => expect(api.put).toHaveBeenCalledTimes(1));
    expect(envois(api.put)[0]).toEqual([
      { enrollment_id: "in-1", score: null, is_absent: true, version: 3 },
    ]);
    await user.click(absente);
    expect(cellule("Ilunga Chantal")).toHaveValue("12,5");
    expect(absente).not.toBeChecked();
  });

  it("dit à l'enseignant que la direction publie", async () => {
    simulerApi(apiQuiEnregistre().reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    expect(await screen.findByText(/La direction les publie/)).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Publier les notes" }),
    ).not.toBeInTheDocument();
  });

  it("ne publie pas tant qu'une note affichée n'est pas enregistrée", async () => {
    const user = userEvent.setup();
    simulerApi(apiQuiEnregistre().reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.update", "grade.publish"] },
    });
    await screen.findByRole("table");
    // L'API garde 12,5 : publier maintenant publierait une autre note.
    await user.clear(cellule("Ilunga Chantal"));
    await user.type(cellule("Ilunga Chantal"), "25");
    await user.click(screen.getByRole("button", { name: "Publier les notes" }));
    expect(
      screen.getByText("Une note affichée n'est pas encore enregistrée."),
    ).toBeVisible();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Publier les notes" }));
    expect(
      await screen.findByRole("alertdialog", { name: /Publier les notes de/ }),
    ).toBeVisible();
  });

  it("envoie la version lue et laisse choisir en cas de conflit", async () => {
    const user = userEvent.setup();
    const recus: LigneEnvoi[][] = [];
    simulerApi({
      [`GET ${CHEMIN}`]: { corps: grille() },
      [`PUT ${CHEMIN}`]: (appel) => {
        const { marks } = appel.corps as { marks: LigneEnvoi[] };
        recus.push(marks);
        const conflit = recus.length === 1;
        return {
          corps: grille({
            conflict_count: conflit ? 1 : 0,
            results: [
              {
                enrollment_id: "in-1",
                status: conflit ? "conflict" : "applied",
                mark: {
                  mark_id: "n-1",
                  enrollment_id: "in-1",
                  score: conflit ? "14.00" : "9.00",
                  is_absent: false,
                  comment: null,
                  status: "draft",
                  version: conflit ? 4 : 5,
                },
              },
            ],
          }),
        };
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("9");
    const alerte = await screen.findByRole(
      "button",
      { name: "Garder 14 pour Ilunga Chantal" },
      { timeout: 3_000 },
    );
    expect(alerte).toBeInTheDocument();
    expect(recus[0]).toEqual([
      { enrollment_id: "in-1", score: "9", is_absent: false, version: 3 },
    ]);
    expect(cellule("Ilunga Chantal")).toHaveValue("9");
    await user.click(
      screen.getByRole("button", { name: "Remplacer par 9 pour Ilunga Chantal" }),
    );
    await waitFor(() => expect(recus).toHaveLength(2), { timeout: 3_000 });
    expect(recus[1]![0]!.version, "version du serveur").toBe(4);
    await waitFor(() =>
      expect(screen.queryByText("Deux valeurs")).not.toBeInTheDocument(),
    );
  });

  it("garde la saisie sur l'appareil quand le réseau tombe, puis la renvoie", async () => {
    const user = userEvent.setup();
    let coupe = true;
    const api = apiQuiEnregistre();
    simulerApi({
      ...api.reponses,
      [`PUT ${CHEMIN}`]: (appel) => {
        if (coupe) throw new TypeError("Failed to fetch");
        return api.put(appel);
      },
    });
    const { unmount } = rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: enseignant,
    });
    await screen.findByRole("table");
    await user.type(cellule("Kabila Aline"), "15");
    expect(
      await screen.findByText(
        "Des notes ne sont pas encore enregistrées.",
        undefined,
        { timeout: 3_000 },
      ),
    ).toBeInTheDocument();
    expect(
      within(ligne("Kabila Aline")).getAllByText("Non enregistrée").length,
    ).toBeGreaterThan(0);
    const garde = window.localStorage.getItem("saas.notes.t-1.ev-1");
    expect(JSON.parse(garde ?? "{}")).toEqual({ "in-2": "15" });

    // L'onglet est fermé puis rouvert, le réseau revenu.
    unmount();
    coupe = false;
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    expect(
      await screen.findByText("Une saisie non enregistrée a été retrouvée."),
    ).toBeInTheDocument();
    expect(cellule("Kabila Aline")).toHaveValue("15");
    await waitFor(() => expect(api.put).toHaveBeenCalled(), { timeout: 3_000 });
    await waitFor(() =>
      expect(window.localStorage.getItem("saas.notes.t-1.ev-1")).toBeNull(),
    );
  });

  it("accepte une colonne collée depuis un tableur", async () => {
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    fireEvent.paste(cellule("Ilunga Chantal"), {
      clipboardData: { getData: () => "10\t\r\nA\t\r\n18,25\t\r\n" },
    });
    expect(cellule("Ilunga Chantal")).toHaveValue("10");
    expect(cellule("Kabila Aline")).toHaveValue("Abs");
    expect(cellule("Mbuyi Benoît")).toHaveValue("18,25");
    await waitFor(() => expect(api.put).toHaveBeenCalledTimes(1), {
      timeout: 3_000,
    });
    expect(envois(api.put)[0]).toHaveLength(3);
  });

  it("se consulte sans se modifier quand la période est fermée", async () => {
    simulerApi({
      [`GET ${CHEMIN}`]: {
        corps: grille({
          editable: false,
          lock_reason: "Cette période est clôturée. La direction peut la rouvrir.",
          evaluation: { ...EVALUATION, editable: false },
          marks: [note(1, "Ilunga Chantal", { is_absent: true, mark_id: "n-1" })],
        }),
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    expect(await screen.findByText(/Cette période est clôturée/)).toBeVisible();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getAllByText("Absent").length).toBeGreaterThan(0);
  });
});

describe("commentaire d'une note", () => {
  it("s'enregistre avec la note, et ne part que s'il a changé", async () => {
    const user = userEvent.setup();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.type(commentaire("Ilunga Chantal"), "Copie rendue en retard ");
    await user.type(cellule("Kabila Aline"), "8");
    await waitFor(
      () =>
        expect(derniers(api.put)).toMatchObject([
          {
            enrollment_id: "in-1",
            score: "12.5",
            is_absent: false,
            comment: "Copie rendue en retard",
          },
          { enrollment_id: "in-2", score: "8", is_absent: false },
        ]),
      { timeout: DELAI_ENREGISTREMENT_MS + 10_000 },
    );
    // La note part avec la version lue ; un commentaire inchangé ne part pas.
    expect(envois(api.put)[0]![0]).toMatchObject({ version: 3 });
    expect(derniers(api.put)[1]).not.toHaveProperty("comment");
    await waitFor(() =>
      expect(
        within(ligne("Ilunga Chantal")).getAllByText("Enregistrée").length,
      ).toBeGreaterThan(0),
    );
  });

  it("garde un commentaire non envoyé sur l'appareil", async () => {
    const user = userEvent.setup();
    simulerApi({ [`GET ${CHEMIN}`]: { corps: grille() } });
    const { unmount } = rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: enseignant,
    });
    await screen.findByRole("table");
    await user.type(commentaire("Kabila Aline"), "Malade");
    await screen.findByText(/n'est pas|ne sont pas encore enregistrées/, undefined, {
      timeout: 3_000,
    });
    unmount();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    expect(commentaire("Kabila Aline")).toHaveValue("Malade");
    await waitFor(() => expect(api.put).toHaveBeenCalled(), { timeout: 3_000 });
    expect(envois(api.put).flat()).toEqual([
      { enrollment_id: "in-2", score: null, is_absent: false, comment: "Malade" },
    ]);
  });

  /** Un collègue a enregistré autre chose entre-temps, puis tout est accepté. */
  function apiEnConflit(serveur: { score: string; comment: string | null }) {
    const recus: LigneEnvoi[][] = [];
    simulerApi({
      [`GET ${CHEMIN}`]: { corps: grille() },
      [`PUT ${CHEMIN}`]: (appel) => {
        const { marks } = appel.corps as { marks: LigneEnvoi[] };
        recus.push(marks);
        const conflit = recus.length === 1;
        return {
          corps: grille({
            results: [
              {
                enrollment_id: "in-1",
                status: conflit ? "conflict" : "applied",
                mark: {
                  mark_id: "n-1",
                  enrollment_id: "in-1",
                  score: conflit ? serveur.score : marks[0]!.score,
                  is_absent: false,
                  comment: conflit
                    ? serveur.comment
                    : (marks[0]!.comment ?? serveur.comment),
                  status: "draft",
                  version: conflit ? 4 : 5,
                },
              },
            ],
          }),
        };
      },
    });
    return recus;
  }

  it("ne demande rien quand un collègue a changé autre chose", async () => {
    const user = userEvent.setup();
    const recus = apiEnConflit({ score: "12.50", comment: "Repris à l'oral" });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("9");
    await waitFor(() => expect(recus).toHaveLength(2), { timeout: 4_000 });
    // La note part avec la version du collègue, sans effacer son commentaire.
    expect(recus[1]).toEqual([
      { enrollment_id: "in-1", score: "9", is_absent: false, version: 4 },
    ]);
    expect(commentaire("Ilunga Chantal")).toHaveValue("Repris à l'oral");
    expect(screen.queryByText("Deux valeurs")).not.toBeInTheDocument();
  });

  it("laisse choisir entre deux commentaires", async () => {
    const user = userEvent.setup();
    const recus = apiEnConflit({ score: "12.50", comment: "Repris à l'oral" });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.type(commentaire("Ilunga Chantal"), "Copie illisible");
    await user.click(
      await screen.findByRole(
        "button",
        { name: "Remplacer par « Copie illisible » pour Ilunga Chantal" },
        { timeout: 3_000 },
      ),
    );
    await waitFor(() => expect(recus).toHaveLength(2), { timeout: 3_000 });
    expect(recus[1]![0]).toMatchObject({
      score: "12.5",
      comment: "Copie illisible",
      version: 4,
    });
  });

  it("se lit par le personnel sur une évaluation publiée", async () => {
    simulerApi({
      [`GET ${CHEMIN}`]: {
        corps: grille({
          editable: false,
          evaluation: { ...EVALUATION, status: "published", editable: false },
          marks: [
            note(1, "Ilunga Chantal", {
              mark_id: "n-1",
              score: "11",
              comment: "Beau travail",
            }),
          ],
        }),
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    const tableau = await screen.findByRole("table");
    expect(
      within(tableau).getByRole("columnheader", { name: "Commentaire" }),
    ).toBeInTheDocument();
    expect(within(tableau).getByText("Beau travail")).toBeInTheDocument();
  });
});

describe("recherche dans la grille", () => {
  it("retrouve un élève sans accents et garde la saisie des autres", async () => {
    const user = userEvent.setup();
    const api = apiQuiEnregistre();
    simulerApi(api.reponses);
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.type(cellule("Kabila Aline"), "25");
    const recherche = screen.getByRole("searchbox", {
      name: "Rechercher un élève",
    });
    await user.type(recherche, "benoit");
    await waitFor(() =>
      expect(
        screen.queryByRole("textbox", { name: /Note de Kabila/ }),
      ).not.toBeInTheDocument(),
    );
    // Son numéro reste celui de la classe.
    expect(within(ligne("Mbuyi Benoît")).getAllByText(/^3/)[0]).toBeInTheDocument();
    // La note refusée est écartée par la recherche : le bouton y ramène.
    await user.click(
      screen.getByRole("button", { name: "Enregistrer maintenant" }),
    );
    await waitFor(() => expect(cellule("Kabila Aline")).toHaveFocus());
    await user.clear(recherche);
    await user.type(recherche, "zzz");
    expect(
      await screen.findByText("Aucun élève ne correspond à « zzz »."),
    ).toBeInTheDocument();
  });
});

describe("repêchage", () => {
  it("signale l'élève qui n'y a pas droit", async () => {
    simulerApi({
      [`GET ${CHEMIN}`]: {
        corps: grille({
          marks: [
            note(1, "Ilunga Chantal", { remedial_closed_at: "75.0" }),
            note(2, "Kabila Aline"),
          ],
        }),
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    expect(
      within(ligne("Ilunga Chantal")).getByText(/Pas de repêchage à 75,0/),
    ).toBeInTheDocument();
    expect(
      within(ligne("Kabila Aline")).queryByText(/Pas de repêchage/),
    ).not.toBeInTheDocument();
  });
});

describe("ligne refusée par l'API", () => {
  it("ne retient pas les notes des autres élèves", async () => {
    const user = userEvent.setup();
    const recus: string[][] = [];
    simulerApi({
      [`GET ${CHEMIN}`]: { corps: grille() },
      [`PUT ${CHEMIN}`]: (appel) => {
        const { marks } = appel.corps as { marks: LigneEnvoi[] };
        recus.push(marks.map((l) => l.enrollment_id));
        if (marks.some((l) => l.enrollment_id === "in-2")) {
          return {
            statut: 404,
            corps: {
              code: "NOT_FOUND",
              message: "Un élève de cette saisie n'est pas inscrit dans la classe.",
              details: [],
              request_id: "req_7",
            },
          };
        }
        return {
          corps: grille({
            results: marks.map((l) => ({
              enrollment_id: l.enrollment_id,
              status: "applied" as const,
              mark: {
                mark_id: "n-3",
                enrollment_id: l.enrollment_id,
                score: l.score,
                is_absent: false,
                comment: null,
                status: "draft",
                version: 1,
              },
            })),
          }),
        };
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, { session: enseignant });
    await screen.findByRole("table");
    await user.type(cellule("Kabila Aline"), "8");
    await user.type(cellule("Mbuyi Benoît"), "9");
    await waitFor(() => expect(recus).toEqual([["in-2", "in-3"], ["in-2"], ["in-3"]]), {
      timeout: 3_000,
    });
    await waitFor(() =>
      expect(
        within(ligne("Mbuyi Benoît")).getAllByText("Enregistrée").length,
      ).toBeGreaterThan(0),
    );
    expect(
      within(ligne("Kabila Aline")).getAllByText("Non enregistrée").length,
    ).toBeGreaterThan(0);
    expect(
      screen.getByText(/n'est pas inscrit dans la classe/),
    ).toBeInTheDocument();
  });
});
