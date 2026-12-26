/** Liste, création, publication et correction des évaluations. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranEvaluation } from "@/features/assessment/evaluation";
import { EcranEvaluations } from "@/features/assessment/evaluations";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { allerA } from "../aide/navigation";
import {
  COURS,
  DETAIL_COURS,
  EVALUATION,
  grille,
  note,
} from "./assessment-jeu";

beforeEach(() => window.localStorage.clear());
afterEach(() => {
  vi.unstubAllGlobals();
  allerA("/");
});

const page = (items: unknown[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

describe("évaluations", () => {
  it("liste les évaluations avec leur avancement", async () => {
    simulerApi({
      "GET /assessment/courses": page([COURS]),
      "GET /assessment/evaluations": page([
        EVALUATION,
        { ...EVALUATION, id: "ev-2", title: "Devoir 1", status: "published" },
      ]),
    });
    rendreEcran(<EcranEvaluations />, {
      url: "/enseignement/evaluations",
      session: { permissions: ["exam.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Évaluations" });
    expect(
      within(tableau).getByRole("link", { name: "Interrogation 1" }),
    ).toHaveAttribute("href", "/enseignement/evaluations/ev-1");
    expect(within(tableau).getAllByText("1 sur 3")).toHaveLength(2);
    expect(within(tableau).getByText("En cours")).toBeInTheDocument();
    expect(within(tableau).getByText("Publiée")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Créer une évaluation" }),
    ).not.toBeInTheDocument();
  });

  it("crée une évaluation dans un cours de l'enseignant", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/courses": page([COURS]),
      "GET /assessment/courses/co-1": { corps: DETAIL_COURS },
      "GET /assessment/evaluations": page([]),
      "POST /assessment/evaluations": { statut: 201, corps: EVALUATION },
    });
    rendreEcran(<EcranEvaluations />, {
      url: "/enseignement/evaluations",
      session: { permissions: ["exam.read", "exam.create"] },
    });
    expect(
      await screen.findByText("Aucune évaluation pour l'instant."),
    ).toBeInTheDocument();
    const ouvrir = await screen.findAllByRole("button", {
      name: "Créer une évaluation",
    });
    await user.click(ouvrir[0]!);
    const feuille = await screen.findByRole("dialog", {
      name: "Créer une évaluation",
    });
    // Un seul cours : déjà choisi. Le semestre n'accueille pas de travaux
    // journaliers ; la période ouverte est proposée.
    const titre = await within(feuille).findByLabelText("Titre");
    expect(within(feuille).getByLabelText("Période")).toHaveTextContent(
      "Période 1",
    );
    expect(within(feuille).getByLabelText("Catégorie")).toHaveTextContent(
      "Travaux journaliers",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Créer l'évaluation" }),
    );
    expect(titre).toHaveAccessibleDescription("Donnez un titre à l'évaluation.");
    await user.type(titre, "Interrogation 1");
    await user.click(
      within(feuille).getByRole("button", { name: "Créer l'évaluation" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.some(([appel]) => appel.methode === "POST"),
      ).toBe(true),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      title: "Interrogation 1",
      class_subject_id: "co-1",
      category_id: "ca-1",
      period_id: "p-1",
      max_score: "20",
      weight: "1",
    });
  });

  it("choisit un cours au-delà du centième par la recherche", async () => {
    const user = userEvent.setup();
    const lointain = {
      ...COURS,
      class_subject_id: "co-101",
      class: { id: "cl-60", display_name: "6e Pédagogie B" },
      subject: { id: "ma-9", name: "Français" },
    };
    const appels = simulerApi({
      "GET /assessment/courses": ({ recherche }) =>
        recherche.get("q") === "français 6e"
          ? page([lointain])
          : { corps: { items: [COURS], page: 1, page_size: 20, total: 101 } },
      "GET /assessment/courses/co-101": {
        corps: { ...DETAIL_COURS, ...lointain },
      },
      "GET /assessment/evaluations": page([]),
      "GET /academics/classes": {
        corps: { items: [COURS.class, lointain.class] },
      },
    });
    rendreEcran(<EcranEvaluations />, {
      url: "/enseignement/evaluations?status=open",
      session: {
        permissions: ["exam.read", "exam.create", "academic.class.read"],
      },
    });
    // La direction filtre par classe ; la liste des classes est entière.
    await user.click(await screen.findByRole("combobox", { name: "Classe" }));
    await user.click(
      await screen.findByRole("option", { name: "6e Pédagogie B" }),
    );
    await waitFor(() =>
      expect(window.location.search).toContain("class_id=cl-60"),
    );

    await user.click(
      screen.getAllByRole("button", { name: "Créer une évaluation" })[0]!,
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Créer une évaluation",
    });
    const choix = within(feuille).getByRole("combobox", { name: "Cours" });
    expect(choix).toHaveValue("");
    await user.click(choix);
    await screen.findByRole("option", { name: /Mathématiques/ });
    // Entrée avant la réponse : la liste montre encore l'ancienne recherche.
    await user.type(choix, "français 6e{Enter}");
    expect(choix).toHaveValue("français 6e");
    await screen.findByRole("option", { name: "Français, 6e Pédagogie B" });
    await user.keyboard("{Enter}");
    expect(choix).toHaveValue("Français, 6e Pédagogie B");
    expect(await within(feuille).findByLabelText("Titre")).toBeInTheDocument();
    const recherches = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ recherche }) => recherche.get("q") === "français 6e");
    expect(recherches[0]!.recherche.get("can_create")).toBe("true");
  });

  it("explique l'absence de barème au lieu d'un formulaire inutilisable", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /assessment/courses": page([COURS]),
      "GET /assessment/courses/co-1": {
        corps: { ...DETAIL_COURS, scheme: null },
      },
      "GET /assessment/evaluations": page([EVALUATION]),
    });
    rendreEcran(<EcranEvaluations />, {
      session: { permissions: ["exam.create"] },
    });
    await user.click(
      await screen.findByRole("button", { name: "Créer une évaluation" }),
    );
    expect(
      await screen.findByText(
        "Aucun barème n'est configuré pour cette classe.",
      ),
    ).toBeInTheDocument();
  });

  it("publie après avoir montré les notes manquantes", async () => {
    const user = userEvent.setup();
    const recus: unknown[] = [];
    simulerApi({
      "GET /assessment/evaluations/ev-1/marks": { corps: grille() },
      "POST /assessment/evaluations/ev-1/publish": (appel) => {
        recus.push(appel.corps);
        return recus.length === 1
          ? {
              statut: 422,
              corps: {
                code: "MARKS_MISSING",
                message: "1 élève(s) sans note ni absence.",
                details: [],
                data: {
                  missing: [
                    { enrollment_id: "in-2", student: note(2, "Kabila Aline").student },
                  ],
                },
              },
            }
          : { corps: { ...EVALUATION, status: "published" } };
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.publish", "grade.update"] },
    });
    await user.click(
      await screen.findByRole("button", { name: "Publier les notes" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Publier les notes" }),
    );
    expect(
      await screen.findByText("Publier avec 1 note manquante ?"),
    ).toBeInTheDocument();
    expect(
      within(screen.getByRole("alertdialog")).getByText("Kabila Aline"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Publier quand même" }),
    );
    await waitFor(() =>
      expect(recus).toEqual([
        { accept_missing: false },
        { accept_missing: true },
      ]),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
  });

  it("publie pour le bulletin sans montrer les notes aux familles", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/evaluations/ev-1/marks": { corps: grille() },
      "POST /assessment/evaluations/ev-1/publish": {
        corps: {
          ...EVALUATION,
          status: "published",
          visible_to_families: false,
        },
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.publish", "grade.update"] },
    });
    await user.click(
      await screen.findByRole("button", { name: "Publier les notes" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(within(dialogue).getByText("Plus d'options"));
    await user.click(
      within(dialogue).getByRole("checkbox", {
        name: "Montrer ces notes aux familles dès maintenant",
      }),
    );
    expect(
      within(dialogue).getByText(/compteront au bulletin, sans que les familles/),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Publier les notes" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toEqual({ accept_missing: false, visible_to_families: false }),
    );
  });

  it("masque aux familles avec un motif, l'explique, puis publie de nouveau", async () => {
    const user = userEvent.setup();
    let evaluation = {
      ...EVALUATION,
      status: "published" as const,
      version: 4,
      editable: false,
    };
    const recus: [string, unknown][] = [];
    const changer = (suite: Partial<typeof EVALUATION>) =>
      (appel: { chemin: string; corps: unknown }) => {
        recus.push([appel.chemin, appel.corps]);
        evaluation = {
          ...evaluation,
          ...suite,
          status: "published",
          version: evaluation.version + 1,
        };
        return { corps: evaluation };
      };
    simulerApi({
      "GET /assessment/evaluations/ev-1/marks": () => ({
        corps: grille({ editable: false, evaluation }),
      }),
      "POST /assessment/evaluations/ev-1/hide": changer({
        visible_to_families: false,
        hidden_reason: "Barème à revoir",
      }),
      "POST /assessment/evaluations/ev-1/show": changer({
        visible_to_families: true,
        hidden_reason: null,
      }),
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.publish"] },
    });
    const menu = () =>
      screen.findByRole("button", { name: "Autres actions sur l'évaluation" });
    await user.click(await menu());
    await user.click(
      await screen.findByRole("menuitem", { name: "Masquer aux familles" }),
    );
    const dialogue = await screen.findByRole("dialog");
    expect(
      within(dialogue).getByText(/comptent toujours au bulletin/),
    ).toBeInTheDocument();
    await user.type(
      within(dialogue).getByLabelText("Motif"),
      "Barème à revoir",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Masquer aux familles" }),
    );
    expect(
      await screen.findByText(
        "Ces notes comptent au bulletin, mais les familles ne les voient pas.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Masquée aux familles")).toBeInTheDocument();
    expect(screen.getByText("Motif : Barème à revoir")).toBeInTheDocument();

    await user.click(await menu());
    expect(
      screen.queryByRole("menuitem", { name: "Masquer aux familles" }),
    ).not.toBeInTheDocument();
    await user.click(
      await screen.findByRole("menuitem", { name: "Publier de nouveau" }),
    );
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", {
        name: "Publier de nouveau",
      }),
    );
    await waitFor(() =>
      expect(screen.queryByText("Masquée aux familles")).not.toBeInTheDocument(),
    );
    expect(recus).toEqual([
      [
        "/assessment/evaluations/ev-1/hide",
        { reason: "Barème à revoir", version: 4 },
      ],
      ["/assessment/evaluations/ev-1/show", { version: 5 }],
    ]);
  });

  it("trie la liste par ses colonnes et filtre les évaluations masquées", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/courses": page([COURS]),
      "GET /assessment/evaluations": page([
        {
          ...EVALUATION,
          status: "published",
          visible_to_families: false,
        },
      ]),
    });
    rendreEcran(<EcranEvaluations />, {
      url: "/enseignement/evaluations",
      session: { permissions: ["exam.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Évaluations" });
    expect(
      within(tableau).getByText("Masquée aux familles"),
    ).toBeInTheDocument();
    const lectures = () =>
      appels.mock.calls
        .map(([a]) => a)
        .filter((a) => a.chemin === "/assessment/evaluations");
    for (const [colonne, tri] of [
      ["Évaluation", "title"],
      ["Date", "date"],
      ["Date", "-date"],
    ] as const) {
      await user.click(
        within(screen.getByRole("table", { name: "Évaluations" })).getByRole(
          "button",
          { name: colonne },
        ),
      );
      await waitFor(() =>
        expect(lectures().at(-1)?.recherche.get("sort")).toBe(tri),
      );
    }
    await user.click(
      screen.getByRole("button", { name: "Autres écrans de notes" }),
    );
    expect(
      await screen.findByRole("menuitem", { name: "Carnet d'un cours" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("menuitem", { name: "Notes manquantes" }),
    ).toBeInTheDocument();
  });

  it("corrige le commentaire d'une note publiée", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/evaluations/ev-1/marks": {
        corps: grille({
          editable: false,
          can_correct: true,
          evaluation: { ...EVALUATION, status: "published" },
          marks: [
            note(1, "Ilunga Chantal", {
              mark_id: "n-1",
              score: "11.00",
              comment: "Bon travail",
              status: "published",
              version: 2,
            }),
          ],
        }),
      },
      "GET /assessment/marks/n-1/history": {
        corps: {
          items: [
            {
              id: "r-1",
              old_score: "11.00",
              new_score: "11.00",
              old_absent: false,
              new_absent: false,
              old_comment: null,
              new_comment: "Bon travail",
              reason: "Commentaire oublié",
              changed_by: { user_id: "u-1", label: "Grâce Kalala" },
              changed_at: "2026-10-20T08:00:00Z",
            },
          ],
        },
      },
      "POST /assessment/marks/n-1/correct": {
        corps: { published_report_cards: 0, family_notified: true },
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.update"] },
    });
    await user.click(
      within(await screen.findByRole("table")).getByRole("button", {
        name: "Corriger la note de Ilunga Chantal",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ilunga Chantal",
    });
    // Seul le commentaire avait changé : l'historique ne répète pas la note.
    const revision = (
      await within(feuille).findByText("Commentaire oublié")
    ).closest("li")!;
    expect(revision).toHaveTextContent("Commentaire : aucun → « Bon travail »");
    expect(revision).not.toHaveTextContent("11 → 11");
    const champ = within(feuille).getByLabelText(/Commentaire/);
    await user.clear(champ);
    await user.type(within(feuille).getByLabelText("Motif"), "Sans objet");
    await user.click(
      within(feuille).getByRole("button", { name: "Corriger la note" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toEqual({
        score: "11",
        is_absent: false,
        comment: null,
        reason: "Sans objet",
        version: 2,
      }),
    );
  });

  it("corrige une note publiée avec un motif et montre son historique", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /assessment/evaluations/ev-1/marks": {
        corps: grille({
          editable: false,
          can_correct: true,
          lock_reason: "Notes publiées : une correction se fait note par note, avec un motif.",
          evaluation: { ...EVALUATION, status: "published" },
          marks: [
            note(1, "Ilunga Chantal", {
              mark_id: "n-1",
              score: "11.00",
              status: "published",
              version: 2,
            }),
            note(2, "Kabila Aline", { mark_id: "n-2", status: "published" }),
          ],
        }),
      },
      "GET /assessment/marks/n-1/history": {
        corps: {
          items: [
            {
              id: "r-1",
              old_score: "10.00",
              new_score: "11.00",
              old_absent: false,
              new_absent: false,
              old_comment: null,
              new_comment: null,
              reason: "Erreur de total",
              changed_by: { user_id: "u-1", label: "Grâce Kalala" },
              changed_at: "2026-10-20T08:00:00Z",
            },
          ],
        },
      },
      "POST /assessment/marks/n-1/correct": {
        corps: { published_report_cards: 1 },
      },
    });
    rendreEcran(<EcranEvaluation id="ev-1" />, {
      session: { permissions: ["grade.update"] },
    });
    const tableau = await screen.findByRole("table");
    expect(within(tableau).getByText("Manquante")).toBeInTheDocument();
    await user.click(
      within(tableau).getByRole("button", {
        name: "Corriger la note de Ilunga Chantal",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ilunga Chantal",
    });
    expect(await within(feuille).findByText("Erreur de total")).toBeVisible();
    expect(within(feuille).getByText(/Grâce Kalala/)).toBeInTheDocument();
    const champ = within(feuille).getByLabelText("Note corrigée sur 20");
    await user.clear(champ);
    await user.type(champ, "14");
    await user.click(
      within(feuille).getByRole("button", { name: "Corriger la note" }),
    );
    expect(
      within(feuille).getByLabelText("Motif"),
    ).toHaveAccessibleDescription("Expliquez la correction.");
    await user.type(within(feuille).getByLabelText("Motif"), "Copie recomptée");
    await user.click(
      within(feuille).getByRole("button", { name: "Corriger la note" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toEqual({
        score: "14",
        is_absent: false,
        reason: "Copie recomptée",
        version: 2,
      }),
    );
    expect(
      await screen.findByText(
        "Le bulletin publié de Ilunga Chantal n'est pas modifié.",
      ),
    ).toBeInTheDocument();
  });
});
