/** Fiches qui se ressemblent : la liste, la décision, et la question à l'enregistrement. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranDoublons } from "@/features/eleves/ecran-doublons";
import { ModifierEleve } from "@/features/eleves/modifier-eleve";
import type { LigneEleve, PaireDoublon } from "@/features/eleves/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { DIRECTION, ELEVE, page, refus } from "./eleves-jeu";

afterEach(() => vi.unstubAllGlobals());

const fiche = (id: string, partiel: Partial<LigneEleve>): LigneEleve => ({
  ...ELEVE,
  id,
  class: ELEVE.current_enrollment!.class,
  enrollment_id: "i-1",
  draft_enrollment: null,
  ...partiel,
});
const PAIRE: PaireDoublon = {
  students: [
    fiche("e-1", {}),
    fiche("e-2", {
      display_name: "Kabilla Aline",
      matricule: "ELV-2026-00009",
      birth_date: "2012-03-15",
      class: null,
      enrollment_id: null,
    }),
  ],
  reasons: ["Nom presque identique", "Dates de naissance voisines"],
  dismissed_at: null,
  dismissed_by: null,
};

describe("doublons possibles", () => {
  it("montre les deux fiches et ce qui les rapproche, puis écarte la paire", async () => {
    const user = userEvent.setup();
    let ecartee = false;
    let panne = true;
    const appels = simulerApi({
      "GET /students/duplicates": () => page(ecartee ? [] : [PAIRE]),
      "POST /students/duplicates/dismiss": () => {
        if (panne) {
          panne = false;
          return {
            statut: 503,
            corps: { code: "UNAVAILABLE", message: "Le service ne répond pas." },
          };
        }
        ecartee = true;
        return { corps: { student_ids: ["e-1", "e-2"], dismissed: true } };
      },
    });
    rendreEcran(<EcranDoublons />, { url: "/eleves/doublons", session: DIRECTION });
    const tableau = await screen.findByRole("table", {
      name: "Fiches qui se ressemblent",
    });
    expect(
      within(tableau).getByRole("link", { name: "Kabila Aline" }),
    ).toHaveAttribute("href", "/eleves/e-1");
    expect(
      within(tableau).getByRole("link", { name: "Kabilla Aline" }),
    ).toHaveAttribute("href", "/eleves/e-2");
    expect(tableau).toHaveTextContent(
      "Nom presque identique, Dates de naissance voisines",
    );
    expect(tableau).toHaveTextContent("ELV-2026-00009 · né(e) le 15/03/2012 · sans classe");
    const ecarter = within(tableau).getByRole("button", {
      name: "Ce sont deux élèves : Kabila Aline et Kabilla Aline",
    });
    await user.click(ecarter);
    // Un échec se lit ; la paire reste à vérifier.
    expect(await screen.findByText("Le service ne répond pas.")).toBeInTheDocument();
    expect(tableau).toHaveTextContent("Kabilla Aline");
    await user.click(ecarter);
    expect(
      await screen.findByText("Aucune fiche ne se ressemble."),
    ).toBeInTheDocument();
    expect(
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ methode }) => methode === "POST")
        .map(({ corps }) => corps),
    ).toEqual(Array(2).fill({ student_ids: ["e-1", "e-2"] }));
  });

  it("remet à vérifier une paire écartée par erreur", async () => {
    const user = userEvent.setup();
    let reprise = false;
    const appels = simulerApi({
      "GET /students/duplicates": ({ recherche }) =>
        page(
          recherche.get("dismissed") === "true" && !reprise
            ? [
                {
                  ...PAIRE,
                  dismissed_at: "2026-10-05T08:00:00Z",
                  dismissed_by: "Jean Mukendi",
                },
              ]
            : [],
        ),
      "POST /students/duplicates/restore": () => {
        reprise = true;
        return { corps: { student_ids: ["e-1", "e-2"], dismissed: false } };
      },
    });
    rendreEcran(<EcranDoublons />, { url: "/eleves/doublons", session: DIRECTION });
    await user.click(await screen.findByRole("radio", { name: "Écartées" }));
    const tableau = await screen.findByRole("table", { name: "Paires écartées" });
    expect(tableau).toHaveTextContent("Écartée le 05/10/2026 par Jean Mukendi");
    await user.click(
      within(tableau).getByRole("button", { name: /^Remettre à vérifier/ }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.some(
          ([{ chemin }]) => chemin === "/students/duplicates/restore",
        ),
      ).toBe(true),
    );
    expect(await screen.findByText("Aucune paire n'est écartée.")).toBeInTheDocument();
  });

  it("reste fermé à qui ne modifie pas les fiches", () => {
    simulerApi({});
    rendreEcran(<EcranDoublons />, {
      url: "/eleves/doublons",
      session: { permissions: ["student.read"] },
    });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText("Doublons possibles")).not.toBeInTheDocument();
  });

  it("pose la question quand une correction rapproche deux fiches, sans bloquer", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /students/e-1": { corps: ELEVE },
      "GET /students/categories": { corps: { items: [] } },
      "PUT /students/e-1": ({ corps }) =>
        (corps as { confirm_duplicate?: boolean }).confirm_duplicate
          ? { corps: { ...ELEVE, version: 3 } }
          : refus("POSSIBLE_DUPLICATE", "Une autre fiche lui ressemble.", {
              duplicates: [
                { ...PAIRE.students[1], reasons: ["Même nom", "Même date de naissance"] },
              ],
              more_count: 2,
              outside_scope_count: 0,
              guardian_duplicates: [],
            }),
    });
    rendreEcran(<ModifierEleve id="e-1" />, {
      url: "/eleves/e-1/modifier",
      session: DIRECTION,
    });
    await user.type(await screen.findByLabelText("Prénom"), "e");
    await user.click(screen.getByRole("button", { name: "Enregistrer la fiche" }));
    const dialogue = await screen.findByRole("dialog", {
      name: "Cet élève existe peut-être déjà",
    });
    expect(dialogue).toHaveTextContent("Même nom, Même date de naissance");
    expect(dialogue).toHaveTextContent("Et 2 autres fiches semblables.");
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer quand même" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-1"));
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode === "PUT")
      .map(({ corps }) => corps);
    expect(envois).toHaveLength(2);
    expect(envois[0]).not.toHaveProperty("confirm_duplicate");
    expect(envois[1]).toMatchObject({ first_name: "Alinee", confirm_duplicate: true });
  });
});
