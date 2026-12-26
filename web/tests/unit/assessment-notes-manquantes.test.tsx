/** Notes manquantes et relance de l'enseignant (UX-ASM-07). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranNotesManquantes } from "@/features/assessment/notes-manquantes";
import type { EvaluationIncomplete } from "@/features/assessment/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { allerA } from "../aide/navigation";

const url = "/enseignement/notes-manquantes";
const DIRECTION = { permissions: ["grade.publish", "grade.read"] };

const incomplete = (
  partiel: Partial<EvaluationIncomplete> = {},
): EvaluationIncomplete => ({
  id: "ev-1",
  title: "Interrogation 1",
  evaluation_date: "2026-10-05",
  status: "open",
  class_subject_id: "co-1",
  class: { id: "cl-1", display_name: "1re Électronique A" },
  subject: { id: "ma-1", name: "Mathématiques" },
  period: {
    id: "p-1",
    name: "Période 1",
    end_date: "2026-11-07",
    open: true,
  },
  teacher: { id: "en-1", display_name: "Kalala Grâce", has_account: true },
  missing_count: 2,
  student_count: 4,
  reminded_at: null,
  reminded_today: false,
  can_remind: true,
  ...partiel,
});

const DICTEE = incomplete({ id: "ev-2", title: "Dictée" });

function rendre(
  items: EvaluationIncomplete[],
  reponses: ReponsesApi = {},
  session: Parameters<typeof rendreEcran>[1] = { url, session: DIRECTION },
) {
  const appels = simulerApi({
    "GET /assessment/missing-marks": {
      corps: { items, page: 1, page_size: 25, total: items.length },
    },
    ...reponses,
  });
  rendreEcran(<EcranNotesManquantes />, session);
  return () =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.methode === "POST")
      .map((appel) => appel.corps);
}

afterEach(() => {
  vi.unstubAllGlobals();
  allerA("/");
});

describe("notes manquantes", () => {
  it("dit combien il en manque, à qui, et relance un enseignant", async () => {
    const user = userEvent.setup();
    const envois = rendre([incomplete(), DICTEE], {
      "POST /assessment/missing-marks/remind": {
        corps: { reminded: 1, teachers: 1, skipped: 0 },
      },
    });
    const tableau = await screen.findByRole("table", {
      name: "Évaluations incomplètes",
    });
    const ligne = within(tableau)
      .getByRole("link", { name: "Interrogation 1" })
      .closest("tr")!;
    expect(ligne).toHaveTextContent("Kalala Grâce");
    expect(ligne).toHaveTextContent("2 sur 4");
    await user.click(
      within(ligne).getByRole("button", {
        name: "Relancer Kalala Grâce pour Interrogation 1",
      }),
    );
    await waitFor(() =>
      expect(envois()).toEqual([{ evaluation_ids: ["ev-1"] }]),
    );
  });

  it("relance d'un coup, sans les évaluations déjà relancées", async () => {
    const user = userEvent.setup();
    const envois = rendre(
      [
        incomplete(),
        DICTEE,
        incomplete({
          id: "ev-3",
          title: "Tableur",
          can_remind: false,
          reminded_today: true,
        }),
        incomplete({
          id: "ev-4",
          title: "Carte",
          can_remind: false,
          teacher: null,
        }),
      ],
      {
        "POST /assessment/missing-marks/remind": {
          statut: 409,
          corps: {
            code: "ALREADY_REMINDED",
            message: "Une relance est déjà partie aujourd'hui.",
            details: [],
          },
        },
      },
    );
    await screen.findByRole("table");
    expect(screen.getAllByText("Relancé aujourd'hui").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Sans enseignant").length).toBeGreaterThan(0);
    await user.click(
      screen.getByRole("button", { name: "Relancer pour ces 2 évaluations" }),
    );
    await waitFor(() =>
      expect(envois()).toEqual([{ evaluation_ids: ["ev-1", "ev-2"] }]),
    );
    expect(
      await screen.findByText("Une relance est déjà partie aujourd'hui."),
    ).toBeInTheDocument();
  });

  it("montre à un enseignant ce qu'il doit compléter, sans relance", async () => {
    rendre([incomplete({ can_remind: false })], {}, {
      url,
      session: { permissions: ["grade.read", "grade.update"] },
    });
    const tableau = await screen.findByRole("table");
    expect(
      within(tableau).getByRole("link", { name: "Interrogation 1" }),
    ).toHaveAttribute("href", "/enseignement/evaluations/ev-1");
    expect(
      screen.queryByRole("button", { name: /Relancer/ }),
    ).not.toBeInTheDocument();
    expect(screen.getByText(/Vos évaluations passées/)).toBeInTheDocument();
  });

  it("le dit quand rien ne manque", async () => {
    rendre([]);
    expect(await screen.findByText("Aucune note ne manque.")).toBeInTheDocument();
  });
});
