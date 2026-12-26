/** Nom des classes et classe pleine, réglés par l'école (FR-ACD-007, FR-ACD-008). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FormulaireClasse } from "@/features/academic/formulaire-classe";
import {
  composerNom,
  type Morceau,
  type Separateur,
} from "@/features/academic/nom-classe";
import { EcranStructure } from "@/features/academic/structure";
import { DialogueInscrire } from "@/features/eleves/dialogues-inscription";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { CLASSE, REGLES, STRUCTURE } from "./academic-jeu";

const GESTION = {
  permissions: ["academic.structure.manage", "academic.class.manage"],
};
const url = "/configuration/structure";

const apercu = (proposed: string, choisi = "1re humanités, option A") => ({
  corps: {
    items: [
      {
        id: "c-1",
        year_name: "2026-2027",
        current: "1re Électronique A",
        proposed,
        custom_name: false,
      },
      {
        id: "c-2",
        year_name: "2026-2027",
        current: "Les pionniers",
        proposed: choisi,
        custom_name: true,
      },
    ],
    examples: [],
  },
});

function api(partiel: ReponsesApi = {}) {
  return simulerApi({
    "GET /academics/structure": { corps: STRUCTURE },
    "GET /academics/class-settings": { corps: REGLES },
    "GET /academics/class-settings/preview": ({ recherche }) =>
      apercu(
        recherche.get("parts") === "grade_code,section_code,parallel"
          ? "1H-ELEC-A"
          : "1re Électronique A",
      ),
    ...partiel,
  });
}

const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter(({ methode }) => methode !== "GET");

async function choisir(
  user: ReturnType<typeof userEvent.setup>,
  feuille: HTMLElement,
  champ: string | RegExp,
  option: string | RegExp,
) {
  await user.click(within(feuille).getByLabelText(champ));
  await user.click(await screen.findByRole("option", { name: option }));
}

afterEach(() => vi.unstubAllGlobals());

describe("nom d'une classe", () => {
  // Les mêmes cas que `module-academic/src/modeles.rs` : l'écran montre ce que le
  // serveur enregistrera.
  it("se compose comme sur le serveur", () => {
    const humanites = { name: "1re humanités", code: "1H" };
    const electronique = { name: "Électronique", code: "ELEC" };
    const cas: [Morceau[], Separateur, typeof electronique | null, string][] = [
      [["grade", "section", "parallel"], "space", electronique, "1re Électronique A"],
      [["grade", "parallel", "section"], "space", electronique, "1re A Électronique"],
      [["grade_code", "section_code", "parallel"], "dash", electronique, "1H-ELEC-A"],
      [["grade_short", "parallel"], "none", electronique, "1reA"],
      [["grade_full", "section", "parallel"], "space", electronique, "1re humanités Électronique A"],
      [["grade", "parallel"], "space", electronique, "1re humanités A"],
      [["grade_code", "section_code", "parallel"], "dash", null, "1H-A"],
    ];
    for (const [name_parts, name_separator, section, attendu] of cas) {
      expect(
        composerNom(
          { name_parts, name_separator },
          { annee: humanites, section, parallele: "A" },
        ),
      ).toBe(attendu);
    }
    expect(
      composerNom(REGLES, {
        annee: { name: "Terminale", code: "T" },
        section: { name: "Sciences", code: "SCI" },
        parallele: "B",
      }),
    ).toBe("Terminale Sciences B");
  });

  it("se règle avec un aperçu sur ses classes, et renomme si on le demande", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /academics/class-settings": {
        corps: { ...REGLES, version: 1, renamed: 1 },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    const regles = await screen.findByRole("region", {
      name: "Règles des classes",
    });
    expect(
      await within(regles).findByText("1re Électronique A"),
    ).toBeInTheDocument();
    await user.click(
      within(regles).getByRole("button", { name: "Modifier le nom des classes" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Nom des classes",
    });
    await choisir(user, feuille, "Année d'études", "Abréviation : 1H, 3P");
    await choisir(user, feuille, /^Section/, "Abréviation : ELEC");
    await user.click(within(feuille).getByRole("radio", { name: "Tiret" }));
    const classes = await within(feuille).findByRole("region", {
      name: "Vos classes avec ce modèle",
    });
    expect(await within(classes).findByText("1H-ELEC-A")).toBeInTheDocument();
    // Tant qu'on ne le demande pas, rien ne change pour les classes déjà créées.
    expect(
      within(classes).queryByRole("img", { name: "devient" }),
    ).not.toBeInTheDocument();
    expect(
      within(feuille).getByText("Seules les prochaines classes suivront ce modèle."),
    ).toBeInTheDocument();

    await user.click(within(feuille).getByRole("radio", { name: "Les renommer" }));
    expect(
      within(classes).getAllByRole("img", { name: "devient" }),
    ).toHaveLength(1);
    // Le nom choisi à la main reste, sauf si on coche la case qui le dit.
    expect(within(classes).getByText("Nom choisi à la main")).toBeInTheDocument();
    const aussi = within(feuille).getByRole("checkbox", {
      name: "Renommer aussi 1 classe nommée à la main",
    });
    expect(aussi).not.toBeChecked();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const demandes = appels.mock.calls.filter(
      ([{ chemin }]) => chemin === "/academics/class-settings/preview",
    );
    const { recherche } = demandes.at(-1)![0];
    expect([recherche.get("parts"), recherche.get("separator")]).toEqual([
      "grade_code,section_code,parallel",
      "dash",
    ]);
    expect(envois(appels)[0]!.corps).toEqual({
      name_parts: ["grade_code", "section_code", "parallel"],
      name_separator: "dash",
      capacity_policy: "warn",
      rename: "automatic",
      version: 0,
    });
  });

  it("n'écrase un nom choisi à la main que si on le coche", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /academics/class-settings": {
        corps: { ...REGLES, version: 1, renamed: 2 },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Modifier le nom des classes" }),
    );
    const feuille = await screen.findByRole("dialog");
    // La section ne s'écrit plus : il ne reste que deux ordres.
    await choisir(user, feuille, /^Section/, "Ne pas l'écrire");
    await user.click(within(feuille).getByLabelText("Ordre"));
    expect(
      (await screen.findAllByRole("option")).map((o) => o.textContent),
    ).toEqual(["1re humanités A", "A 1re humanités"]);
    await user.click(screen.getByRole("option", { name: "A 1re humanités" }));
    await user.click(within(feuille).getByRole("radio", { name: "Les renommer" }));
    await user.click(await within(feuille).findByRole("checkbox"));
    expect(
      within(feuille).getByText("Nom choisi à la main, remplacé"),
    ).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() => expect(envois(appels)).toHaveLength(1));
    expect(envois(appels)[0]!.corps).toMatchObject({
      name_parts: ["parallel", "grade"],
      rename: "all",
    });
  });

  it("montre sous le champ les deux classes que le modèle confondrait", async () => {
    const user = userEvent.setup();
    const message =
      "« 1re A » désignerait deux classes : 1re Électronique A et 1re Commerciale A. Ajoutez un morceau au modèle.";
    api({
      "PUT /academics/class-settings": {
        statut: 409,
        corps: {
          code: "CLASS_NAME_TAKEN",
          message,
          details: [`name_parts : ${message}`],
        },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Modifier le nom des classes" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() =>
      expect(
        within(feuille).getByLabelText("Année d'études"),
      ).toHaveAccessibleDescription(message),
    );
  });
});

describe("formulaire d'une classe", () => {
  const ouvrir = (
    classe: typeof CLASSE | undefined,
    campus: { id: string; name: string; active: boolean }[],
    partiel: ReponsesApi = {},
  ) => {
    const appels = api({
      "GET /school/campuses": { corps: { items: campus } },
      ...partiel,
    });
    rendreEcran(
      <FormulaireClasse
        anneeId="a-2026"
        classe={classe}
        surFin={() => {}}
        surAnnulation={() => {}}
      />,
      {
        url: "/scolarite/classes",
        session: {
          permissions: ["academic.class.manage", "tenant.settings.read"],
        },
      },
    );
    return appels;
  };
  const PRINCIPAL = { id: "k-1", name: "Principal", active: true };

  it("annonce le nom que la classe portera, sans parler de campus sur un seul site", async () => {
    const user = userEvent.setup();
    ouvrir(undefined, [PRINCIPAL], {
      "GET /academics/class-settings": {
        corps: {
          ...REGLES,
          name_parts: ["grade_code", "section_code", "parallel"],
          name_separator: "dash",
        },
      },
    });
    await user.click(await screen.findByLabelText("Grade"));
    await user.click(await screen.findByRole("option", { name: /1re humanités/ }));
    await user.click(screen.getByLabelText("Section"));
    await user.click(await screen.findByRole("option", { name: "Électronique" }));
    await user.type(screen.getByLabelText("Parallèle"), "B");
    expect(screen.getByLabelText(/^Nom affiché/)).toHaveAccessibleDescription(
      "Vide : « 1H-ELEC-B », selon le modèle de l'école.",
    );
    expect(screen.queryByLabelText(/Campus/)).not.toBeInTheDocument();
  });

  it("laisse un nom automatique suivre son parallèle, et garde un nom choisi", async () => {
    const user = userEvent.setup();
    const LIMETE = { id: "k-2", name: "Limete", active: true };
    const appels = ouvrir(CLASSE, [PRINCIPAL, LIMETE], {
      "PUT /academics/classes/c-1": { corps: CLASSE },
    });
    const nom = await screen.findByLabelText(/^Nom affiché/);
    expect(nom).toHaveValue("");
    expect(nom).toHaveAccessibleDescription(
      "Vide : « 1re Électronique A », selon le modèle de l'école.",
    );
    expect(await screen.findByLabelText(/Campus/)).toBeInTheDocument();
    const parallele = screen.getByLabelText("Parallèle");
    await user.clear(parallele);
    await user.type(parallele, "C");
    expect(nom).toHaveAccessibleDescription(
      "Vide : « 1re Électronique C », selon le modèle de l'école.",
    );
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la classe" }),
    );
    await waitFor(() => expect(envois(appels)).toHaveLength(1));
    expect(envois(appels)[0]!.corps).toMatchObject({
      parallel_code: "C",
      display_name: null,
    });
  });

  it("montre un nom choisi à la main tel qu'il est", async () => {
    ouvrir({ ...CLASSE, custom_name: true, display_name: "Les pionniers" }, [
      PRINCIPAL,
    ]);
    expect(await screen.findByLabelText(/^Nom affiché/)).toHaveValue(
      "Les pionniers",
    );
  });
});

describe("classe pleine", () => {
  it("s'avertit ou se refuse, au choix de l'école", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /academics/class-settings": {
        corps: { ...REGLES, capacity_policy: "block", version: 1, renamed: 0 },
      },
    });
    rendreEcran(<EcranStructure />, { url, session: GESTION });
    expect(
      await screen.findByText(
        "L'application avertit ; la personne qui inscrit peut confirmer.",
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "Modifier la règle des classes pleines",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Quand une classe est pleine",
    });
    await user.click(within(feuille).getByRole("radio", { name: "Refuser" }));
    expect(
      within(feuille).getByText(
        "L'inscription est refusée, y compris pour la direction.",
      ),
    ).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer la règle" }),
    );
    await waitFor(() => expect(envois(appels)).toHaveLength(1));
    // Le nom des classes ne bouge pas au passage.
    expect(envois(appels)[0]!.corps).toEqual({
      name_parts: REGLES.name_parts,
      name_separator: "space",
      capacity_policy: "block",
      version: 0,
    });
  });

  it("refuse sans proposer de confirmer quand l'école bloque", async () => {
    const user = userEvent.setup();
    const message =
      "1re Électronique A compte 40 élèves pour 40 places. L'école ne dépasse pas la capacité d'une classe : choisissez-en une autre, ou augmentez ses places.";
    const appels = simulerApi({
      "GET /academics/classes": { corps: { items: [CLASSE] } },
      "POST /enrollments": {
        statut: 409,
        corps: { code: "CLASS_CAPACITY_REACHED", message, details: [] },
      },
    });
    rendreEcran(
      <DialogueInscrire
        eleve={{ id: "e-1", display_name: "Kabila Aline" }}
        surFermeture={() => {}}
      />,
      {
        url: "/eleves/e-1",
        session: { permissions: ["enrollment.create", "academic.class.read"] },
      },
    );
    const fenetre = await screen.findByRole("dialog");
    await user.click(await within(fenetre).findByLabelText(/^Classe/));
    await user.click(
      await screen.findByRole("option", { name: /1re Électronique A/ }),
    );
    const inscrire = within(fenetre).getByRole("button", { name: /^Inscrire/ });
    await user.click(inscrire);
    expect(await within(fenetre).findByText(message)).toBeInTheDocument();
    // Un second envoi redemande la même chose : l'accord n'est jamais envoyé.
    await user.click(within(fenetre).getByRole("button", { name: /^Inscrire/ }));
    await waitFor(() => expect(envois(appels)).toHaveLength(2));
    for (const { corps } of envois(appels)) {
      expect(corps).not.toMatchObject({ confirm_capacity: true });
    }
  });
});
