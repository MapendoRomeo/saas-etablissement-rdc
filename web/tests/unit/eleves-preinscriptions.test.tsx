/** Préinscription : brouillon à l'inscription, confirmation, abandon, tri et filtre. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FicheEleve } from "@/features/eleves/fiche-eleve";
import { ListeEleves } from "@/features/eleves/liste-eleves";
import { ListeInscriptions } from "@/features/eleves/liste-inscriptions";
import { NouvelEleve } from "@/features/eleves/nouvel-eleve";
import type { LigneInscription } from "@/features/eleves/types";
import { aujourdhui } from "@/lib/format";
import { rendreEcran, simulerApi } from "../aide/ecran";
import {
  CLASSE_A,
  CLASSE_B,
  DIRECTION,
  ELEVE,
  INSCRIPTION,
  LIGNE_INSCRIPTION,
  TUTEUR,
  page,
  refus,
} from "./eleves-jeu";

afterEach(() => vi.unstubAllGlobals());

const CLASSES = { corps: { items: [CLASSE_A, CLASSE_B] } };
const BROUILLON: LigneInscription = { ...LIGNE_INSCRIPTION, status: "draft" };
const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter(({ methode }) => methode === "POST")
    .map(({ chemin, corps }) => [chemin, corps]);

async function ouvrirLesActions(user: ReturnType<typeof userEvent.setup>) {
  const tableau = await screen.findByRole("table", {
    name: "Inscriptions 2026-2027",
  });
  await user.click(
    within(tableau).getByRole("button", { name: "Actions pour Kabila Aline" }),
  );
}

describe("préinscription", () => {
  it("préinscrit un élève dont le dossier est incomplet", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /academics/classes": CLASSES,
      "GET /students/categories": { corps: { items: [] } },
      "GET /guardians": page([TUTEUR]),
      "POST /students": { statut: 201, corps: { ...ELEVE, id: "e-8" } },
    });
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    const eleve = await screen.findByRole("region", { name: "Élève" });
    await user.type(within(eleve).getByLabelText("Nom"), "Ilunga");
    await user.type(within(eleve).getByLabelText("Prénom"), "Élodie");
    await user.click(within(eleve).getByRole("radio", { name: "Féminin" }));
    await user.type(within(eleve).getByLabelText("Date de naissance"), "2012-03-14");
    const tuteurs = screen.getByRole("region", { name: "Tuteurs" });
    await user.type(within(tuteurs).getByLabelText("Nom"), "Ilunga");
    await user.type(within(tuteurs).getByLabelText("Prénom"), "Rose");
    await user.type(within(tuteurs).getByLabelText(/^Téléphone/), "081 234 56 78");
    await user.click(within(tuteurs).getByLabelText("Lien avec l'élève"));
    await user.click(await screen.findByRole("option", { name: /Mère/ }));
    // Sans classe, il n'y a rien à préinscrire.
    const preinscrire = () =>
      screen.queryByRole("checkbox", { name: /Préinscription, dossier incomplet/ });
    expect(preinscrire()).toBeNull();
    await user.click(screen.getByLabelText(/^Classe/));
    await user.click(await screen.findByRole("option", { name: /Électronique A/ }));
    await user.click(preinscrire()!);
    await user.click(screen.getByRole("button", { name: "Préinscrire l'élève" }));
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-8"));
    expect(envois(appels)[0]![1]).toMatchObject({ class_id: "c-a", draft: true });
  });

  it("confirme une préinscription, classe pleine comprise", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([BROUILLON]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/i-1/confirm": ({ corps }) =>
        (corps as { confirm_capacity: boolean }).confirm_capacity
          ? { corps: LIGNE_INSCRIPTION }
          : refus("CLASS_FULL", "1re Électronique A compte 40 élèves pour 40 places."),
    });
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: DIRECTION,
    });
    await ouvrirLesActions(user);
    // L'élève n'est pas dans la classe : ni départ, ni changement à enregistrer.
    expect(screen.queryByRole("menuitem", { name: "Enregistrer un départ" })).toBeNull();
    await user.click(
      await screen.findByRole("menuitem", { name: "Confirmer l'inscription" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Confirmer l'inscription de Kabila Aline",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Confirmer l'inscription" }),
    );
    expect(
      await within(dialogue).findByText(/compte 40 élèves pour 40 places/),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Confirmer quand même" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const saisie = {
      class_id: "c-a",
      enrollment_date: aujourdhui(),
      version: 3,
    };
    expect(envois(appels)).toEqual([
      ["/enrollments/i-1/confirm", { ...saisie, confirm_capacity: false }],
      ["/enrollments/i-1/confirm", { ...saisie, confirm_capacity: true }],
    ]);
  });

  it("abandonne une préinscription avec son motif", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([BROUILLON]),
      "GET /academics/classes": CLASSES,
      "POST /enrollments/i-1/abandon": {
        corps: { ...LIGNE_INSCRIPTION, status: "archived" },
      },
    });
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: DIRECTION,
    });
    await ouvrirLesActions(user);
    await user.click(
      await screen.findByRole("menuitem", { name: "Abandonner la préinscription" }),
    );
    const dialogue = await screen.findByRole("dialog");
    const abandonner = within(dialogue).getByRole("button", {
      name: "Abandonner la préinscription",
    });
    await user.click(abandonner);
    expect(envois(appels)).toEqual([]);
    await user.type(within(dialogue).getByLabelText("Motif"), "Parti ailleurs");
    await user.click(abandonner);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels)).toEqual([
      ["/enrollments/i-1/abandon", { reason: "Parti ailleurs", version: 3 }],
    ]);
  });

  it("se confirme depuis la fiche, tant que son année est ouverte", async () => {
    const user = userEvent.setup();
    const fiche = (annee: string) => ({
      ...ELEVE,
      current_enrollment: null,
      enrollments: [
        {
          ...INSCRIPTION,
          status: "draft" as const,
          class_history: [],
          academic_year: { ...INSCRIPTION.academic_year, status: annee },
        },
      ],
    });
    let annee = "active";
    simulerApi({
      "GET /students/e-1": () => ({ corps: fiche(annee) }),
      "GET /academics/classes": CLASSES,
    });
    const ouvrir = () =>
      rendreEcran(<FicheEleve id="e-1" />, { url: "/eleves/e-1", session: DIRECTION });
    const { unmount } = ouvrir();
    await user.click(
      await screen.findByRole("button", { name: "Confirmer l'inscription" }),
    );
    expect(
      await screen.findByRole("dialog", {
        name: "Confirmer l'inscription de Kabila Aline",
      }),
    ).toBeInTheDocument();
    unmount();

    // Jamais confirmée avant la clôture : l'élève s'inscrit pour la nouvelle année.
    annee = "closed";
    ouvrir();
    expect(
      await screen.findByRole("button", { name: "Inscrire dans une classe" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Confirmer l'inscription" }),
    ).not.toBeInTheDocument();
  });

  it("filtre tous les états d'inscription, et trie par une colonne", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /enrollments": page([BROUILLON]),
      "GET /academics/classes": CLASSES,
    });
    rendreEcran(<ListeInscriptions />, {
      url: "/eleves/inscriptions",
      session: DIRECTION,
    });
    const tableau = await screen.findByRole("table");
    expect(tableau).toHaveTextContent("Préinscription");
    await user.click(within(tableau).getByRole("button", { name: /^Classe/ }));
    await waitFor(() =>
      expect(appels.mock.lastCall![0].recherche.get("sort")).toBe("class"),
    );
    await user.click(screen.getByRole("combobox", { name: "Statut" }));
    const choix = (await screen.findAllByRole("option")).map(
      ({ textContent }) => textContent,
    );
    expect(choix).toEqual(
      expect.arrayContaining([
        "Préinscription",
        "En cours",
        "Transféré",
        "Retiré",
        "Terminée",
        "Archivée",
      ]),
    );
  });
});

describe("liste des élèves", () => {
  it("signale les préinscrits, se trie, et mène aux doublons possibles", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /students": page([
        {
          ...ELEVE,
          class: null,
          enrollment_id: null,
          draft_enrollment: { id: "i-1", class: { id: "c-a", display_name: "1re Électronique A" } },
        },
      ]),
      "GET /academics/classes": CLASSES,
      "GET /students/categories": { corps: { items: [] } },
      "GET /enrollments": page([]),
    });
    rendreEcran(<ListeEleves />, { url: "/eleves", session: DIRECTION });
    const tableau = await screen.findByRole("table");
    expect(tableau).toHaveTextContent("Préinscrit, 1re Électronique A");
    await user.click(within(tableau).getByRole("button", { name: /^Matricule/ }));
    await waitFor(() =>
      expect(
        appels.mock.calls.some(
          ([{ chemin, recherche }]) =>
            chemin === "/students" && recherche.get("sort") === "matricule",
        ),
      ).toBe(true),
    );
    await user.click(
      screen.getByRole("button", { name: "Autres actions sur les élèves" }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Doublons possibles" }),
    );
    expect(window.location.pathname).toBe("/eleves/doublons");
  });
});
