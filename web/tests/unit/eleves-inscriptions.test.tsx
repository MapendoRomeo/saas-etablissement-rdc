import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ListeInscriptions } from "@/features/eleves/liste-inscriptions";
import { OperationEnLot } from "@/features/eleves/operation-en-lot";
import { rendreEcran, simulerApi } from "../aide/ecran";
import {
  CLASSE_A,
  CLASSE_B,
  DIRECTION,
  LIGNE_INSCRIPTION,
  page,
  refus,
} from "./eleves-jeu";

afterEach(() => vi.unstubAllGlobals());

const CLASSES = { corps: { items: [CLASSE_A, CLASSE_B] } };
const AUTRE = {
  ...LIGNE_INSCRIPTION,
  id: "i-2",
  student: {
    ...LIGNE_INSCRIPTION.student,
    id: "e-2",
    display_name: "Mbuyi Benoît",
    matricule: "ELV-2026-00002",
  },
};

describe("inscriptions de l'année", () => {
  it("enregistre un départ daté et motivé depuis la liste", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([LIGNE_INSCRIPTION]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/i-1/withdraw": { corps: LIGNE_INSCRIPTION },
    });
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: DIRECTION,
    });
    const tableau = await screen.findByRole("table", {
      name: "Inscriptions 2026-2027",
    });
    await user.click(
      within(tableau).getByRole("button", {
        name: "Actions pour Kabila Aline",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Enregistrer un départ" }),
    );
    const dialogue = await screen.findByRole("dialog");
    await user.type(
      within(dialogue).getByLabelText("Motif du départ"),
      "Déménagement",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer le départ" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find(({ methode }) => methode === "POST")!;
    expect(envoi.corps).toMatchObject({ reason: "Déménagement", version: 3 });
  });

  it("affiche le refus de terminer une année qui court encore", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([LIGNE_INSCRIPTION]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/batch/complete": refus(
        "YEAR_NOT_FINISHED",
        "L'année 2026-2027 se termine le 02/07/2027.",
      ),
    });
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: DIRECTION,
    });
    await screen.findByRole("table");
    await user.click(
      screen.getByRole("button", {
        name: "Autres actions sur les inscriptions",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Terminer les inscriptions de l'année",
      }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Terminer les inscriptions" }),
    );
    expect(
      await screen.findByText("L'année 2026-2027 se termine le 02/07/2027."),
    ).toBeInTheDocument();
    expect(
      appels.mock.calls
        .map(([appel]) => appel)
        .find(({ methode }) => methode === "POST")!.corps,
    ).toEqual({ year_id: "a-2026" });
  });

  it("explique l'absence d'année scolaire", () => {
    simulerApi({});
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: { ...DIRECTION, current_year: null },
    });
    expect(
      screen.getByText("Aucune année scolaire n'est ouverte."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Ouvrir une année" }),
    ).toHaveAttribute("href", "/configuration/annees");
  });
});

describe("opérations en lot", () => {
  it("change de classe les élèves cochés, en confirmant une classe pleine", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([LIGNE_INSCRIPTION, AUTRE]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/batch/change-class": ({ corps }) =>
        (corps as { confirm_capacity: boolean }).confirm_capacity
          ? { corps: { count: 1, class: CLASSE_B } }
          : refus("CLASS_FULL", "1re Électronique B compte 30 élèves pour 30 places."),
    });
    rendreEcran(<OperationEnLot operation="changement" />, {
      url: "/eleves/inscriptions/lot?operation=changement",
      session: DIRECTION,
    });
    await user.click(await screen.findByLabelText("Classe actuelle"));
    await user.click(
      await screen.findByRole("option", { name: "1re Électronique A" }),
    );
    await user.click(
      await screen.findByRole("checkbox", { name: /Kabila Aline/ }),
    );
    expect(screen.getByText(/1 sur 2 élèves/)).toBeInTheDocument();
    await user.click(screen.getByLabelText("Nouvelle classe"));
    await user.click(
      await screen.findByRole("option", { name: /Électronique B/ }),
    );
    await user.type(screen.getByLabelText("Motif"), "Équilibrage");
    await user.click(screen.getByRole("button", { name: "Changer 1 élève" }));
    await user.click(
      await screen.findByRole("button", { name: "Continuer quand même" }),
    );
    await waitFor(() =>
      expect(window.location.pathname).toBe("/eleves/inscriptions"),
    );
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode === "POST");
    expect(envois).toHaveLength(2);
    expect(envois[1]!.corps).toMatchObject({
      enrollment_ids: ["i-2"],
      class_id: "c-b",
      reason: "Équilibrage",
      confirm_capacity: true,
    });
  });

  it("mène vers la création des classes quand l'année d'accueil n'en a pas", async () => {
    simulerApi({
      "GET /academics/classes": ({ recherche }) =>
        recherche.get("year_id") === "a-2026" ? { corps: { items: [] } } : CLASSES,
    });
    rendreEcran(<OperationEnLot operation="reinscription" />, {
      url: "/eleves/inscriptions/lot",
      session: DIRECTION,
    });
    expect(
      await screen.findByText("L'année 2026-2027 n'a pas encore de classe."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Créer les classes" })).toHaveAttribute(
      "href",
      "/scolarite/classes?annee=a-2026",
    );
  });

  it("réinscrit les élèves qui ne sont pas encore dans l'année d'accueil", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([LIGNE_INSCRIPTION, AUTRE]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/batch": {
        statut: 201,
        corps: { count: 2, class: CLASSE_A },
      },
    });
    rendreEcran(<OperationEnLot operation="reinscription" />, {
      url: "/eleves/inscriptions/lot",
      session: DIRECTION,
    });
    await user.click(await screen.findByLabelText("Classe d'origine"));
    await user.click(
      await screen.findByRole("option", { name: "1re Électronique B" }),
    );
    await screen.findByRole("checkbox", { name: /Kabila Aline/ });
    await user.click(screen.getByLabelText("Nouvelle classe"));
    await user.click(
      await screen.findByRole("option", { name: /Électronique A/ }),
    );
    await user.click(
      screen.getByRole("button", { name: "Réinscrire 2 élèves" }),
    );
    await waitFor(() =>
      expect(window.location.pathname).toBe("/eleves/inscriptions"),
    );
    const lecture = appels.mock.calls
      .map(([appel]) => appel)
      .find(({ chemin }) => chemin === "/enrollments")!;
    expect(lecture.recherche.get("not_enrolled_in")).toBe("a-2026");
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find(({ methode }) => methode === "POST")!;
    expect(envoi.corps).toMatchObject({
      student_ids: ["e-1", "e-2"],
      class_id: "c-a",
    });
  });
});
