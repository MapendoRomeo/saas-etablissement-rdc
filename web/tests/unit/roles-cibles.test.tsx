import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ChoixCible, PorteeNommee } from "@/features/roles/cibles";
import type { PorteeRole } from "@/lib/roles/portee";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

/**
 * Cibles d'une portée, nommées et choisies par leur nom (US-03-03, US-03-06) :
 * aucun identifiant à l'écran, aucune lecture sans entité précise, cible
 * supprimée ou non visible dite en clair. Aucune donnée réelle.
 */

const CLASSE = "0195f0a0-0000-7000-8000-0000000000b2";
const CAMPUS = "0195f0a0-0000-7000-8000-0000000000a1";
const GRADE = "0195f0a0-0000-7000-8000-0000000000b1";
const NIVEAU = "0195f0a0-0000-7000-8000-0000000000c1";
const SECTION = "0195f0a0-0000-7000-8000-0000000000d1";

const LECTURE = ["academic.class.read", "tenant.settings.read"];

const STRUCTURE = {
  levels: [
    {
      id: NIVEAU,
      code: "secondaire",
      name: "Secondaire",
      cycles: [
        {
          id: "c-1",
          name: "Humanités",
          grades: [
            { id: GRADE, name: "1re", active: true },
            { id: "g-2", name: "2e (ancienne)", active: false },
          ],
        },
      ],
    },
  ],
  sections: [{ id: SECTION, name: "Électronique", active: true }],
};

const API: ReponsesApi = {
  "GET /academics/structure": { corps: STRUCTURE },
  "GET /school/campuses": {
    corps: { items: [{ id: CAMPUS, name: "Campus Centre", active: true }] },
  },
  [`GET /academics/classes/${CLASSE}`]: {
    corps: { id: CLASSE, display_name: "1re Électronique A" },
  },
};

function nommer(scopes: PorteeRole[], permissions = LECTURE) {
  return rendreEcran(
    <p data-testid="portee">
      <PorteeNommee scopes={scopes} />
    </p>,
    { session: { permissions } },
  );
}

const texte = () => screen.getByTestId("portee").textContent;

afterEach(() => vi.unstubAllGlobals());

describe("PorteeNommee", () => {
  it("nomme chaque entité, dans l'ordre des types", async () => {
    simulerApi(API);
    nommer([
      { type: "class", id: CLASSE },
      { type: "section", id: SECTION },
      { type: "grade", id: GRADE },
      { type: "education_level", id: NIVEAU },
      { type: "campus", id: CAMPUS },
    ]);
    await waitFor(() => {
      expect(texte()).toBe(
        "Campus Centre, niveau Secondaire, grade 1re, section Électronique, classe 1re Électronique A",
      );
    });
  });

  it("ne lit rien quand aucune entité précise n'est visée", () => {
    const appels = simulerApi({});
    nommer([
      { type: "school", id: null },
      { type: "class", id: null },
    ]);
    expect(texte()).toBe("Toute l'école, toutes les classes");
    expect(appels).not.toHaveBeenCalled();
  });

  it("dit en clair qu'une cible a disparu ou n'est pas visible", async () => {
    simulerApi({
      ...API,
      [`GET /academics/classes/${CLASSE}`]: {
        statut: 404,
        corps: { code: "NOT_FOUND", message: "Introuvable.", details: [] },
      },
    });
    const { unmount } = nommer([
      { type: "campus", id: GRADE },
      { type: "class", id: CLASSE },
    ]);
    await waitFor(() => {
      expect(texte()).toBe(
        "Campus supprimé ou non visible, classe supprimée ou non visible",
      );
    });
    unmount();

    const appels = simulerApi({});
    nommer([{ type: "grade", id: GRADE }], []);
    expect(texte()).toBe("Grade supprimé ou non visible");
    expect(appels).not.toHaveBeenCalled();
  });

  it("ne dit pas supprimée une classe dont la lecture échoue", async () => {
    simulerApi({
      [`GET /academics/classes/${CLASSE}`]: {
        statut: 500,
        corps: { code: "INTERNAL_ERROR", message: "Panne.", details: [] },
      },
    });
    nommer([{ type: "class", id: CLASSE }]);
    await waitFor(() => {
      expect(texte()).toBe("Classe (nom indisponible)");
    });
  });
});

describe("ChoixCible", () => {
  it("propose les entités actives et rend leur identifiant", async () => {
    simulerApi(API);
    const surChangement = vi.fn();
    const user = userEvent.setup();
    rendreEcran(
      <ChoixCible
        type="grade"
        valeur={null}
        surChangement={surChangement}
        id="cible"
      />,
      { session: { permissions: LECTURE } },
    );
    const champ = screen.getByRole("combobox");
    expect(champ).toHaveAttribute("placeholder", "Tous les grades");
    await user.click(champ);
    const options = await screen.findAllByRole("option");
    // Le niveau distingue deux grades du même nom.
    expect(options.map((option) => option.textContent)).toEqual([
      "1reSecondaire",
    ]);
    await user.click(options[0]!);
    expect(surChangement).toHaveBeenCalledWith(GRADE);
  });

  it("garde le nom d'une classe d'une autre année, absente de la liste", async () => {
    simulerApi({ ...API, "GET /academics/classes": { corps: { items: [] } } });
    rendreEcran(
      <ChoixCible type="class" valeur={CLASSE} surChangement={vi.fn()} />,
      { session: { permissions: LECTURE } },
    );
    await waitFor(() => {
      expect(screen.getByRole("combobox")).toHaveValue("1re Électronique A");
    });
  });

  it("explique une liste vide à qui n'y a pas accès", async () => {
    const appels = simulerApi({});
    const user = userEvent.setup();
    rendreEcran(
      <ChoixCible type="campus" valeur={null} surChangement={vi.fn()} />,
    );
    await user.click(screen.getByRole("combobox"));
    expect(
      await screen.findByText("Vous n'avez pas accès à cette liste."),
    ).toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });
});
