import { screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranCreationEmploye } from "@/features/personnel/ecran-creation";
import { routeur } from "../aide/navigation";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { EMPLOYE } from "./personnel-jeu";

const LECTURES: ReponsesApi = {
  "GET /staff/functions": { corps: { items: [{ name: "Enseignant" }] } },
  "GET /staff/contract-types": {
    corps: {
      items: [
        {
          id: "ct-1",
          code: "CDI",
          name: "Durée indéterminée",
          description: null,
          active: true,
          version: 1,
        },
      ],
    },
  },
};
const PERMISSIONS = [
  "employee.create",
  "teacher.manage",
  "contract.create",
  "contract.update",
];

function ouvrir(reponses: ReponsesApi = {}, permissions = PERMISSIONS) {
  const appels = simulerApi({ ...LECTURES, ...reponses });
  rendreEcran(<EcranCreationEmploye />, {
    url: "/personnel/nouveau",
    session: { permissions },
  });
  return {
    envois: () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ methode }) => methode === "POST")
        .map(({ corps }) => corps as Record<string, unknown>),
  };
}

async function identite(user: UserEvent) {
  await user.type(screen.getByLabelText("Nom"), "Kabila");
  await user.type(screen.getByLabelText("Prénom"), "Irène");
  await user.type(screen.getByLabelText("Fonction"), "Comptable");
}

const enregistrer = (user: UserEvent) =>
  user.click(screen.getByRole("button", { name: "Enregistrer l'employé" }));

afterEach(() => vi.unstubAllGlobals());

describe("nouvel employé", () => {
  it("enregistre identité, profil et contrat ensemble, montant en unité mineure", async () => {
    // Sans pause entre les frappes : ce long parcours dépassait le délai sur une machine lente.
    const user = userEvent.setup({ delay: null });
    const { envois } = ouvrir({
      "POST /staff/employees": { statut: 201, corps: EMPLOYE },
    });
    await identite(user);
    await user.click(screen.getByLabelText("Cette personne enseigne"));
    await user.click(screen.getByLabelText("Saisir le contrat maintenant"));
    await enregistrer(user);
    // Ce qui est ouvert devient obligatoire.
    expect(
      await screen.findByText("3 champs sont à corriger."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Secondaire" }));
    await user.click(screen.getByLabelText("Type de contrat"));
    await user.click(
      await screen.findByRole("option", { name: "Durée indéterminée" }),
    );
    await user.type(screen.getByLabelText(/Heures par semaine/), "17,5");
    await user.type(
      screen.getByLabelText("Salaire de base mensuel"),
      "450,50",
    );
    await enregistrer(user);
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]).toMatchObject({
      last_name: "Kabila",
      first_name: "Irène",
      function_title: "Comptable",
      gender: null,
      teacher: { teacher_type: "secondary", qualifications: null },
      contract: {
        contract_type_id: "ct-1",
        weekly_hours: "17.5",
        base_salary_minor: 45_050,
        currency: "USD",
        activate: true,
      },
    });
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/personnel/e-1"),
    );
  });

  it("ajoute un autre type de contrat après le premier, sans quitter la saisie", async () => {
    const user = userEvent.setup();
    const { envois } = ouvrir({
      "POST /staff/contract-types": {
        statut: 201,
        corps: {
          id: "ct-2",
          code: "CDD",
          name: "Contrat à durée déterminée",
          description: null,
          active: true,
          version: 1,
        },
      },
    });
    await user.click(await screen.findByLabelText("Saisir le contrat maintenant"));
    // Celui que l'école a déjà ne se repropose pas.
    expect(await screen.findByRole("button", { name: "Ajouter CDD" })).toBeEnabled();
    expect(
      screen.queryByRole("button", { name: "Ajouter CDI" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: /^Gérer les types de contrat/ }),
    ).toHaveAttribute("href", "/configuration/listes");
    await user.click(screen.getByRole("button", { name: "Ajouter CDD" }));
    await waitFor(() =>
      expect(envois()).toEqual([
        { code: "CDD", name: "Contrat à durée déterminée" },
      ]),
    );
  });

  it("n'envoie ni profil ni contrat quand ils ne sont pas demandés", async () => {
    const user = userEvent.setup();
    const { envois } = ouvrir(
      { "POST /staff/employees": { statut: 201, corps: EMPLOYE } },
      ["employee.create"],
    );
    expect(
      screen.queryByLabelText("Saisir le contrat maintenant"),
    ).not.toBeInTheDocument();
    await identite(user);
    await enregistrer(user);
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]).not.toHaveProperty("teacher");
    expect(envois()[0]).not.toHaveProperty("contract");
  });

  it("propose de rattacher la personne déjà connue plutôt que de la doubler", async () => {
    const user = userEvent.setup();
    let premier = true;
    const { envois } = ouvrir({
      "POST /staff/employees": () => {
        if (!premier) return { statut: 201, corps: EMPLOYE };
        premier = false;
        return {
          statut: 409,
          corps: {
            code: "POSSIBLE_DUPLICATE",
            message: "Une personne du même nom existe déjà.",
            data: {
              candidates: [
                {
                  person: { id: "p-7", display_name: "Kabila Irène" },
                  employee_id: null,
                  teacher_id: null,
                  profiles: ["guardian"],
                },
              ],
            },
          },
        };
      },
    });
    await identite(user);
    await enregistrer(user);
    const dialogue = await screen.findByRole("dialog", {
      name: "Cette personne est-elle déjà connue ?",
    });
    expect(within(dialogue).getByText("parent d'élève")).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "C'est cette personne" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(2));
    expect(envois()[1]).toMatchObject({
      last_name: "Kabila",
      person_id: "p-7",
    });
  });

  it("place un refus de l'API sous le champ du contrat concerné", async () => {
    const user = userEvent.setup();
    ouvrir({
      "POST /staff/employees": {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "Certaines informations sont invalides.",
          details: ["contract.weekly_hours : Volume refusé."],
        },
      },
    });
    await identite(user);
    await user.click(screen.getByLabelText("Saisir le contrat maintenant"));
    await user.click(screen.getByLabelText("Type de contrat"));
    await user.click(
      await screen.findByRole("option", { name: "Durée indéterminée" }),
    );
    await user.type(screen.getByLabelText("Salaire de base mensuel"), "0");
    await enregistrer(user);
    await waitFor(() =>
      expect(
        screen.getByLabelText(/Heures par semaine/),
      ).toHaveAccessibleDescription("Volume refusé."),
    );
    expect(screen.getByLabelText("Nom")).toHaveValue("Kabila");
  });

  it("refuse l'écran à qui ne peut pas créer d'employé", () => {
    ouvrir({}, ["employee.read"]);
    expect(
      screen.getByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
  });
});
