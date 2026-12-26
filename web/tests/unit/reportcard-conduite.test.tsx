/** Conduite et application de toute une classe, saisies par son titulaire. */

import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranConduite } from "@/features/reportcard/conduite";
import { EcranBulletins } from "@/features/reportcard/ecran-bulletins";
import type { GrilleConduite } from "@/features/reportcard/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { allerA } from "../aide/navigation";
import { ANNEE, CLASSE, SEMESTRE } from "./reportcard-donnees";

const url = "/enseignement/bulletins/conduite?class_id=c-1&period_id=s-1";
const TITULAIRE = {
  permissions: ["reportcard.read", "grade.update"],
  profiles: {
    teacher_id: "en-1",
    student_id: null,
    guardian_id: null,
    employee_id: null,
  },
};

const ligne = (
  rang: number,
  nom: string,
  partiel: Partial<GrilleConduite["items"][number]> = {},
) => ({
  id: `b-${rang}`,
  enrollment_id: `i-${rang}`,
  student: { id: `e-${rang}`, matricule: `ELV-${rang}`, display_name: nom },
  status: "generated" as const,
  conduct: null,
  application: null,
  version: 3,
  editable: true,
  ...partiel,
});

function grille(partiel: Partial<GrilleConduite> = {}): GrilleConduite {
  return {
    class: CLASSE,
    year: { id: "a-2026", name: "2026-2027" },
    period: SEMESTRE,
    conduct_scale: [],
    application_scale: [],
    not_generated: 0,
    total: 3,
    items: [
      ligne(1, "Ilunga Chantal", { conduct: "Bonne", status: "reviewed" }),
      ligne(2, "Kabila Aline"),
      ligne(3, "Mbuyi Benoît", {
        status: "published",
        editable: false,
        conduct: "Très bonne",
      }),
    ],
    ...partiel,
  };
}

function rendre(depart: GrilleConduite, reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    "GET /report-cards/appraisals": { corps: depart },
    ...reponses,
  });
  rendreEcran(<EcranConduite />, { url, session: TITULAIRE });
  return appels;
}

afterEach(() => {
  vi.unstubAllGlobals();
  allerA("/");
});

describe("grille de conduite", () => {
  it("enregistre en une fois les seules lignes modifiées, avec leur version", async () => {
    const user = userEvent.setup();
    const appels = rendre(grille(), {
      "PUT /report-cards/appraisals": { corps: { ...grille(), updated: 2 } },
    });
    const conduite = await screen.findByLabelText("Conduite de Kabila Aline");
    expect(
      screen.getByRole("button", { name: "Enregistrer la classe" }),
    ).toBeDisabled();
    await user.type(conduite, "Assez bonne");
    await user.type(
      screen.getByLabelText("Application de Ilunga Chantal"),
      "Bonne",
    );
    // Publié, le bulletin se lit seulement.
    expect(
      screen.queryByLabelText("Conduite de Mbuyi Benoît"),
    ).not.toBeInTheDocument();
    expect(screen.getByText("Très bonne")).toBeInTheDocument();
    expect(
      screen.getByText(/2 élèves modifiés · un bulletin déjà relu/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la classe" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "PUT")?.[0].corps,
      ).toEqual({
        class_id: "c-1",
        period_id: "s-1",
        entries: [
          { id: "b-1", conduct: "Bonne", application: "Bonne", version: 3 },
          {
            id: "b-2",
            conduct: "Assez bonne",
            application: "",
            version: 3,
          },
        ],
      }),
    );
  });

  it("propose l'échelle de l'école et dit quand une ligne a changé entre-temps", async () => {
    const user = userEvent.setup();
    rendre(
      grille({ conduct_scale: [{ code: "B", label: "Bonne" }], items: [ligne(2, "Kabila Aline")] }),
      {
        "PUT /report-cards/appraisals": {
          statut: 409,
          corps: {
            code: "VERSION_CONFLICT",
            message: "Cette fiche a changé.",
            details: [],
          },
        },
      },
    );
    await user.click(await screen.findByLabelText("Conduite de Kabila Aline"));
    await user.click(await screen.findByRole("option", { name: "B · Bonne" }));
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la classe" }),
    );
    expect(
      await screen.findByText(/a changé entre-temps/),
    ).toBeInTheDocument();
    // La saisie refusée reste à l'écran.
    expect(screen.getByLabelText("Conduite de Kabila Aline")).toHaveTextContent(
      "B · Bonne",
    );
  });

  it("explique qu'il faut des bulletins générés", async () => {
    const vide = {
      id: null,
      status: null,
      version: null,
      editable: false,
    } as const;
    rendre(
      grille({
        total: 1,
        not_generated: 1,
        items: [ligne(1, "Ilunga Chantal", vide)],
      }),
    );
    expect(
      await screen.findByText(
        "Les bulletins de cette classe ne sont pas encore générés.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Enregistrer la classe" }),
    ).not.toBeInTheDocument();
  });

  it("s'ouvre depuis les bulletins, pour qui remplit la conduite de la classe seulement", async () => {
    // Le serveur le dit : le titulaire, ou celui qui le remplace ce jour-là.
    const api = (can_appraise: boolean) =>
      simulerApi({
        "GET /academics/classes": { corps: { items: [CLASSE] } },
        "GET /academics/years/a-2026": { corps: ANNEE },
        "GET /report-cards": { corps: { items: [], can_appraise } },
      });
    const ouvrir = () =>
      rendreEcran(<EcranBulletins />, {
        url: "/enseignement/bulletins?class_id=c-1&period_id=s-1",
        session: TITULAIRE,
      });
    api(true);
    const { unmount } = ouvrir();
    expect(
      await screen.findByRole("link", { name: "Conduite et application" }),
    ).toHaveAttribute(
      "href",
      "/enseignement/bulletins/conduite?class_id=c-1&period_id=s-1",
    );
    unmount();
    api(false);
    ouvrir();
    await screen.findByText("Aucun bulletin publié pour cette période.");
    expect(
      screen.queryByRole("link", { name: "Conduite et application" }),
    ).not.toBeInTheDocument();
  });
});

