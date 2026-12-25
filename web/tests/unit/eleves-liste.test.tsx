import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ListeEleves } from "@/features/eleves/liste-eleves";
import { ListeFamilles } from "@/features/eleves/liste-familles";
import type { LigneEleve } from "@/features/eleves/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { CLASSE_A, DIRECTION, ELEVE, TUTEUR, page } from "./eleves-jeu";

const LIGNE: LigneEleve = {
  ...ELEVE,
  class: { id: "c-a", display_name: "1re Électronique A" },
  enrollment_id: "i-1",
  category: null,
};
const CLASSES = { corps: { items: [CLASSE_A] } };

afterEach(() => vi.unstubAllGlobals());

describe("liste des élèves", () => {
  it("affiche l'année de travail et filtre par classe", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /students": page([LIGNE], 140),
      "GET /academics/classes": CLASSES,
    });
    rendreEcran(<ListeEleves />, { url: "/eleves", session: DIRECTION });
    const tableau = await screen.findByRole("table", {
      name: "Élèves de l'établissement",
    });
    expect(
      within(tableau).getByRole("link", { name: "Kabila Aline" }),
    ).toHaveAttribute("href", "/eleves/e-1");
    expect(within(tableau).getByText("ELV-2026-00001")).toBeInTheDocument();
    expect(within(tableau).getByText("14/03/2012")).toBeInTheDocument();
    expect(screen.getByText("140 élèves")).toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Classe" }));
    await user.click(
      await screen.findByRole("option", { name: "1re Électronique A" }),
    );
    expect(window.location.search).toBe("?class_id=c-a");
    const dernier = appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.chemin === "/students")
      .at(-1)!;
    expect(dernier.recherche.get("class_id")).toBe("c-a");
    expect(dernier.recherche.get("year_id")).toBe("a-2026");
  });

  it("ne propose l'inscription qu'avec la permission", async () => {
    simulerApi({ "GET /students": page([]) });
    const { unmount } = rendreEcran(<ListeEleves />, {
      url: "/eleves",
      session: { permissions: ["student.read"] },
    });
    expect(
      await screen.findByText("Aucun élève n'est encore enregistré."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Inscrire un élève" }),
    ).not.toBeInTheDocument();
    unmount();

    rendreEcran(<ListeEleves />, {
      url: "/eleves",
      session: { permissions: ["student.read", "student.create"] },
    });
    const liens = await screen.findAllByRole("link", {
      name: "Inscrire un élève",
    });
    expect(liens[0]).toHaveAttribute("href", "/eleves/nouveau");
  });
});

describe("familles", () => {
  it("présente chaque tuteur avec ses enfants, son lien et son accès", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /guardians": page([TUTEUR]),
      "POST /guardians/links/l-1/verify": { corps: {} },
    });
    rendreEcran(<ListeFamilles />, {
      url: "/eleves/familles",
      session: DIRECTION,
    });
    const tableau = await screen.findByRole("table", {
      name: "Tuteurs et leurs enfants",
    });
    expect(within(tableau).getByText("Kabila Irène")).toBeInTheDocument();
    expect(
      within(tableau).getByRole("link", { name: "Kabila Aline" }),
    ).toHaveAttribute("href", "/eleves/e-1");
    // Le titre de la colonne dit déjà « Lien ».
    expect(within(tableau).getByText("À vérifier")).toBeInTheDocument();
    expect(within(tableau).getByText("Sans accès")).toBeInTheDocument();

    await user.click(
      within(tableau).getByRole("button", {
        name: "Actions pour Kabila Irène",
      }),
    );
    // Pas d'invitation tant qu'aucun lien n'est vérifié.
    expect(
      screen.queryByRole("menuitem", { name: "Inviter" }),
    ).not.toBeInTheDocument();
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Vérifier le lien avec Kabila Aline",
      }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Confirmer le lien" }),
    );
    expect(
      appels.mock.calls.some(
        ([appel]) => appel.chemin === "/guardians/links/l-1/verify",
      ),
    ).toBe(true);
  });
});
