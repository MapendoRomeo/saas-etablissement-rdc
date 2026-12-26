/** Catégories d'élèves et types de contrat (FR-FIN-001, FR-TNT-009, UX-TNT-09). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ChampsComplementsEleve } from "@/features/eleves/champs-eleve";
import { Formulaire, useFormulaire } from "@/components/formulaire";
import { z } from "zod";
import { EcranListes } from "@/features/tenant/listes-ecole";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const INTERNES = {
  id: "k-1",
  code: "INTERNES",
  name: "Internes",
  active: true,
  version: 2,
  student_count: 14,
};
const CDI = {
  id: "ct-1",
  code: "CDI",
  name: "Durée indéterminée",
  description: "Temps plein",
  active: true,
  version: 1,
};
const url = "/configuration/listes";
const DIRECTION = [
  "student.read",
  "student.update",
  "contract.read",
  "contract.create",
  "contract.update",
];

function api(partiel: ReponsesApi = {}) {
  return simulerApi({
    "GET /students/categories": { corps: { items: [INTERNES] } },
    "GET /staff/contract-types": { corps: { items: [CDI] } },
    ...partiel,
  });
}

const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter(({ methode }) => methode !== "GET")
    .map(({ methode, chemin, corps }) => [methode, chemin, corps]);

afterEach(() => vi.unstubAllGlobals());

describe("catégories d'élèves", () => {
  it("se créent, se renomment et se désactivent", async () => {
    const user = userEvent.setup();
    const appels = api({
      "POST /students/categories": { statut: 201, corps: INTERNES },
      "PUT /students/categories/k-1": { corps: INTERNES },
    });
    rendreEcran(<EcranListes />, { url, session: { permissions: DIRECTION } });
    const categories = await screen.findByRole("table", {
      name: "Catégories d'élèves",
    });
    expect(
      within(categories).getByRole("row", { name: /^Internes/ }),
    ).toHaveTextContent("14");
    await user.click(
      screen.getByRole("button", { name: "Ajouter une catégorie" }),
    );
    let feuille = within(
      await screen.findByRole("dialog", { name: "Ajouter une catégorie" }),
    );
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer la catégorie" }),
    );
    expect(
      (await feuille.findAllByText(/Indiquez le nom de la catégorie\./)).length,
    ).toBeGreaterThan(0);
    await user.type(feuille.getByLabelText("Nom"), "Boursiers");
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer la catégorie" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    await user.click(
      screen.getAllByRole("button", { name: "Modifier Internes" })[0]!,
    );
    feuille = within(
      await screen.findByRole("dialog", { name: "Modifier « Internes »" }),
    );
    await user.clear(feuille.getByLabelText("Nom"));
    await user.type(feuille.getByLabelText("Nom"), "Internat");
    await user.click(
      feuille.getByRole("switch", { name: "Proposée dans la fiche des élèves" }),
    );
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer la catégorie" }),
    );
    await waitFor(() => expect(envois(appels)).toHaveLength(2));
    expect(envois(appels)).toEqual([
      ["POST", "/students/categories", { name: "Boursiers", active: true }],
      [
        "PUT",
        "/students/categories/k-1",
        { name: "Internat", active: false, version: 2 },
      ],
    ]);
  });

  it("se tiennent par le comptable, pas par un rôle limité à une classe", async () => {
    api();
    const { unmount } = rendreEcran(<EcranListes />, {
      url,
      session: { permissions: ["student.read", "fee.manage"] },
    });
    expect(
      await screen.findByRole("button", { name: "Ajouter une catégorie" }),
    ).toBeInTheDocument();
    // Ses droits ne couvrent pas les contrats : la section n'existe pas pour lui.
    expect(screen.queryByText("Types de contrat")).not.toBeInTheDocument();
    unmount();
    rendreEcran(<EcranListes />, {
      url,
      session: {
        permissions: ["student.read", "student.update"],
        limited_permissions: ["student.update"],
      },
    });
    await screen.findByRole("table", { name: "Catégories d'élèves" });
    expect(
      screen.queryByRole("button", { name: "Ajouter une catégorie" }),
    ).not.toBeInTheDocument();
  });

  it("disent qu'on n'y a pas accès plutôt qu'une page vide", async () => {
    api();
    // Un rôle composé par l'école : les frais, sans les élèves ni les contrats.
    rendreEcran(<EcranListes />, {
      url,
      session: { permissions: ["fee.manage"] },
    });
    expect(
      await screen.findByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
  });

  it("propose de recharger quand quelqu'un d'autre a changé la même", async () => {
    const user = userEvent.setup();
    api({
      "PUT /students/categories/k-1": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cet élément a été modifié entre-temps.",
          details: [],
        },
      },
    });
    rendreEcran(<EcranListes />, { url, session: { permissions: DIRECTION } });
    await user.click(
      (await screen.findAllByRole("button", { name: "Modifier Internes" }))[0]!,
    );
    const feuille = within(await screen.findByRole("dialog"));
    await user.type(feuille.getByLabelText("Nom"), " de semaine");
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer la catégorie" }),
    );
    expect(
      await feuille.findByRole("button", { name: "Charger la version actuelle" }),
    ).toBeInTheDocument();
    expect(feuille.getByLabelText("Nom")).toHaveValue("Internes de semaine");
  });

  const schema = z.object({ category_id: z.string() });
  function Fiche({ categorie }: { categorie: string }) {
    const formulaire = useFormulaire({
      schema,
      valeurs: { category_id: categorie },
    });
    return (
      <Formulaire formulaire={formulaire} surEnvoi={() => {}}>
        <ChampsComplementsEleve />
      </Formulaire>
    );
  }

  it("apparaissent dans la fiche de l'élève dès qu'il y en a une", async () => {
    const user = userEvent.setup();
    const ANCIENNE = { ...INTERNES, id: "k-2", name: "Demi-pension", active: false };
    simulerApi({ "GET /students/categories": { corps: { items: [] } } });
    const vide = rendreEcran(<Fiche categorie="" />, {});
    await screen.findByLabelText(/^Adresse/);
    expect(screen.queryByLabelText(/^Catégorie/)).not.toBeInTheDocument();
    vide.unmount();

    simulerApi({
      "GET /students/categories": { corps: { items: [INTERNES, ANCIENNE] } },
    });
    const neuve = rendreEcran(<Fiche categorie="" />, {});
    await user.click(await screen.findByLabelText(/^Catégorie/));
    expect(
      (await screen.findAllByRole("option")).map((o) => o.textContent),
    ).toEqual(["Aucune", "Internes"]);
    neuve.unmount();

    // Désactivée depuis, celle que l'élève porte se lit encore.
    rendreEcran(<Fiche categorie="k-2" />, {});
    expect(await screen.findByLabelText(/^Catégorie/)).toHaveTextContent(
      "Demi-pension (désactivée)",
    );
  });
});

describe("types de contrat", () => {
  it("s'ajoutent, se renomment et se désactivent à tout moment", async () => {
    const user = userEvent.setup();
    const appels = api({
      "POST /staff/contract-types": { statut: 201, corps: CDI },
      "PUT /staff/contract-types/ct-1": { corps: CDI },
    });
    rendreEcran(<EcranListes />, { url, session: { permissions: DIRECTION } });
    await screen.findByRole("table", { name: "Types de contrat" });
    await user.click(
      screen.getByRole("button", { name: "Ajouter un type de contrat" }),
    );
    let feuille = within(
      await screen.findByRole("dialog", { name: "Ajouter un type de contrat" }),
    );
    await user.type(feuille.getByLabelText("Nom"), "Vacation du soir");
    await user.type(feuille.getByLabelText("Abréviation"), "vac");
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer le type de contrat" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    await user.click(
      screen.getAllByRole("button", { name: "Modifier Durée indéterminée" })[0]!,
    );
    feuille = within(await screen.findByRole("dialog"));
    await user.click(
      feuille.getByRole("switch", { name: "Proposé dans les nouveaux contrats" }),
    );
    await user.click(
      feuille.getByRole("button", { name: "Enregistrer le type de contrat" }),
    );
    await waitFor(() => expect(envois(appels)).toHaveLength(2));
    expect(envois(appels)).toEqual([
      [
        "POST",
        "/staff/contract-types",
        { name: "Vacation du soir", code: "VAC", active: true },
      ],
      [
        "PUT",
        "/staff/contract-types/ct-1",
        {
          name: "Durée indéterminée",
          code: "CDI",
          active: false,
          // Écrite par l'API, elle n'est pas perdue au passage.
          description: "Temps plein",
          version: 1,
        },
      ],
    ]);
  });
});
