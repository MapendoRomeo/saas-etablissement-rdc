/** Carnet du cours (UX-ASM-04) : lire tout un cours, saisir dans la grille. */

import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranCarnet } from "@/features/assessment/carnet";
import type {
  Carnet,
  ColonneCarnet,
  LigneCarnet,
  LigneEnvoi,
} from "@/features/assessment/types";
import { rendreEcran, simulerApi, type AppelRecu } from "../aide/ecran";
import { allerA } from "../aide/navigation";
import { COURS, DETAIL_COURS, EVALUATION, note } from "./assessment-jeu";

const CARNET = "/assessment/courses/co-1/gradebook";
const url = "/enseignement/carnet?class_subject_id=co-1&period_id=p-1";
const enseignant = { permissions: ["grade.update", "grade.read"] };

const OUVERTE: ColonneCarnet = {
  ...EVALUATION,
  id: "ev-2",
  title: "Interrogation 2",
  max_score: "10.00",
  lock_reason: null,
};
const PUBLIEE: ColonneCarnet = {
  ...EVALUATION,
  status: "published",
  editable: false,
  lock_reason: "Notes publiées.",
};

const eleve = (
  rang: number,
  nom: string,
  partiel: Partial<LigneCarnet> = {},
): LigneCarnet => ({
  enrollment_id: `in-${rang}`,
  student: note(rang, nom).student,
  joined_on: "2026-09-07",
  marks: [],
  total: null,
  max_total: null,
  percentage: null,
  missing_marks: 0,
  ...partiel,
});

const marque = (evaluation: string, score: string | null, version = 1) => ({
  evaluation_id: evaluation,
  mark_id: `n-${evaluation}`,
  score,
  is_absent: false,
  comment: null,
  status: "draft",
  version,
});

function carnet(partiel: Partial<Carnet> = {}): Carnet {
  return {
    ...COURS,
    period: DETAIL_COURS.periods[1]!,
    periods: DETAIL_COURS.periods,
    evaluations: [PUBLIEE, OUVERTE],
    students: [
      eleve(1, "Ilunga Chantal", {
        marks: [marque("ev-1", "12.50"), marque("ev-2", "4.00", 3)],
        percentage: "51.3",
      }),
      eleve(2, "Kabila Aline", { missing_marks: 1 }),
    ],
    provisional: true,
    ...partiel,
  };
}

/** L'API enregistre chaque évaluation à part, comme sur sa page. */
function api(depart: Carnet = carnet(), refuser?: LigneEnvoi) {
  const put = vi.fn((appel: AppelRecu) => {
    const { marks } = appel.corps as { marks: LigneEnvoi[] };
    const id = appel.chemin.split("/")[3]!;
    return {
      corps: {
        evaluation: { ...OUVERTE, id },
        editable: true,
        lock_reason: null,
        can_correct: false,
        marks: [],
        results: marks.map((ligne) => ({
          enrollment_id: ligne.enrollment_id,
          status: refuser ? "conflict" : "applied",
          mark: {
            mark_id: "n",
            enrollment_id: ligne.enrollment_id,
            score: refuser?.score ?? ligne.score,
            is_absent: ligne.is_absent,
            comment: null,
            status: "draft",
            version: (ligne.version ?? 0) + 1,
          },
        })),
      },
    };
  });
  const appels = simulerApi({
    [`GET ${CARNET}`]: { corps: depart },
    "PUT /assessment/evaluations/ev-2/marks": put,
    "PUT /assessment/evaluations/ev-3/marks": put,
  });
  const envois = () =>
    put.mock.calls.map(([appel]) => [
      appel.chemin.split("/")[3],
      (appel.corps as { marks: LigneEnvoi[] }).marks,
    ]);
  return { appels, envois };
}

const cellule = (nom: string, titre = "Interrogation 2") =>
  screen.getByRole("textbox", { name: new RegExp(`^${nom}, ${titre}`) });

beforeEach(() => window.localStorage.clear());
afterEach(() => {
  vi.unstubAllGlobals();
  allerA("/");
});

describe("carnet du cours", () => {
  it("montre chaque évaluation en colonne et n'ouvre que celles en saisie", async () => {
    const { appels } = api();
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    const tableau = await screen.findByRole("table");
    expect(
      within(tableau).getByRole("link", { name: "Interrogation 1" }),
    ).toHaveAttribute("href", "/enseignement/evaluations/ev-1");
    expect(within(tableau).getByText("Publiée")).toBeInTheDocument();
    expect(within(tableau).getByText("En saisie")).toBeInTheDocument();
    // La colonne publiée se lit ; l'autre se saisit.
    expect(within(tableau).getAllByRole("textbox")).toHaveLength(2);
    const ilunga = within(tableau)
      .getByRole("rowheader", { name: /Ilunga/ })
      .closest("tr")!;
    expect(ilunga).toHaveTextContent("12,5");
    expect(ilunga).toHaveTextContent("51,3 %");
    expect(screen.getByText(/Elle est provisoire/)).toBeInTheDocument();
    expect(screen.getByText(/1 note manquante/)).toBeInTheDocument();
    expect(
      appels.mock.calls[0]![0].recherche.get("period_id"),
      "la période de l'adresse",
    ).toBe("p-1");
  });

  it("enregistre avec la version lue, et relit la moyenne", async () => {
    const user = userEvent.setup();
    const { appels, envois } = api();
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("9{Enter}");
    expect(cellule("Kabila Aline")).toHaveFocus();
    await user.keyboard("a");
    expect(cellule("Kabila Aline")).toHaveValue("Abs");
    await waitFor(() => expect(envois()).toHaveLength(1), { timeout: 3_000 });
    expect(envois()[0]).toEqual([
      "ev-2",
      [
        { enrollment_id: "in-1", score: "9", is_absent: false, version: 3 },
        { enrollment_id: "in-2", score: null, is_absent: true },
      ],
    ]);
    const lectures = () =>
      appels.mock.calls.filter(([a]) => a.chemin === CARNET).length;
    await waitFor(() => expect(lectures()).toBe(2));
    expect(await screen.findByText(/Enregistré à/)).toBeInTheDocument();
  });

  it("refuse une note hors bornes sans retenir les autres", async () => {
    const user = userEvent.setup();
    const { envois } = api();
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("12");
    await user.click(cellule("Kabila Aline"));
    await user.keyboard("7");
    expect(cellule("Ilunga Chantal")).toHaveAttribute("aria-invalid", "true");
    expect(cellule("Ilunga Chantal")).toHaveAccessibleDescription(
      /comprise entre 0 et 10/,
    );
    await waitFor(() => expect(envois()).toHaveLength(1), { timeout: 3_000 });
    expect(envois()[0]![1]).toEqual([
      { enrollment_id: "in-2", score: "7", is_absent: false },
    ]);
  });

  it("nomme l'élève et l'évaluation d'un conflit", async () => {
    const user = userEvent.setup();
    api(carnet(), { enrollment_id: "in-1", score: "8.00", is_absent: false });
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    await screen.findByRole("table");
    await user.click(cellule("Ilunga Chantal"));
    await user.keyboard("9");
    const garder = await screen.findByRole(
      "button",
      { name: "Garder 8 pour Ilunga Chantal" },
      { timeout: 3_000 },
    );
    expect(garder.closest("li")).toHaveTextContent("Interrogation 2");
    await user.click(garder);
    expect(cellule("Ilunga Chantal")).toHaveValue("8");
  });

  it("colle un bloc copié d'un tableur sur plusieurs évaluations", async () => {
    const { envois } = api(
      carnet({
        evaluations: [
          PUBLIEE,
          OUVERTE,
          { ...OUVERTE, id: "ev-3", title: "Devoir" },
        ],
      }),
    );
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    await screen.findByRole("table");
    fireEvent.paste(cellule("Ilunga Chantal"), {
      clipboardData: { getData: () => "5\t6\r\n7,5\ta\r\n" },
    });
    expect(cellule("Kabila Aline", "Devoir")).toHaveValue("Abs");
    await waitFor(() => expect(envois()).toHaveLength(2), { timeout: 3_000 });
    expect(envois().map(([id, marks]) => [id, (marks as LigneEnvoi[]).map((l) => l.score)])).toEqual([
      ["ev-2", ["5", "7.5"]],
      ["ev-3", ["6", null]],
    ]);
  });

  it("se consulte seulement quand la période est fermée", async () => {
    api(
      carnet({
        period: { ...DETAIL_COURS.periods[1]!, open: false },
        evaluations: [{ ...OUVERTE, editable: false }],
      }),
    );
    rendreEcran(<EcranCarnet />, { url, session: enseignant });
    expect(
      await screen.findByText("« Période 1 » est fermée à la saisie."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Enregistrer maintenant" }),
    ).not.toBeInTheDocument();
  });

  it("propose les cours quand aucun n'est choisi", async () => {
    simulerApi({
      "GET /assessment/courses": {
        corps: { items: [COURS], page: 1, page_size: 25, total: 1 },
      },
    });
    rendreEcran(<EcranCarnet />, {
      url: "/enseignement/carnet",
      session: enseignant,
    });
    const tableau = await screen.findByRole("table", { name: "Cours" });
    expect(
      within(tableau).getByRole("link", { name: "Mathématiques" }),
    ).toHaveAttribute("href", "/enseignement/carnet?class_subject_id=co-1");
  });
});
