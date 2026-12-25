/**
 * Écran type du produit : liste filtrable + formulaire en feuille latérale.
 * Sert de modèle aux écrans métier et vérifie l'assemblage du socle.
 */

import * as React from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture } from "@/lib/api/requetes";
import { SiPermission, useAnnee } from "@/lib/session";
import { allerA } from "../aide/navigation";
import { rendreEcran, simulerApi } from "../aide/ecran";

type Eleve = {
  id: string;
  last_name: string;
  first_name: string;
  matricule: string;
  status: "active" | "archived";
};

const schemaEleve = z.object({
  last_name: texteRequis("Indiquez le nom de l'élève."),
  first_name: texteRequis("Indiquez le prénom de l'élève."),
  sex: choixRequis("Choisissez le sexe."),
  matricule: texteOptionnel(30),
});

function FormulaireEleve({ surFin }: { surFin: () => void }) {
  const formulaire = useFormulaire({
    schema: schemaEleve,
    valeurs: { last_name: "", first_name: "", sex: "", matricule: "" },
  });
  const creer = useEcriture<z.output<typeof schemaEleve>, Eleve>({
    chemin: "/students",
    invalide: ["/students"],
    succes: "Élève enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={creer.mutateAsync}>
      <ChampTexte nom="last_name" libelle="Nom" />
      <ChampTexte nom="first_name" libelle="Prénom" />
      <ChampChoix
        nom="sex"
        libelle="Sexe"
        options={[
          { valeur: "F", libelle: "Féminin" },
          { valeur: "M", libelle: "Masculin" },
        ]}
      />
      <ChampTexte nom="matricule" libelle="Matricule" facultatif />
      <ActionsFormulaire
        libelle="Enregistrer l'élève"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function EcranEleves() {
  const { annee } = useAnnee();
  const [ouvert, setOuvert] = React.useState(false);
  const liste = useListe<Eleve>("/students", {
    filtres: ["status"],
    parametres: { year_id: annee?.id },
  });
  const ajouter = (
    <SiPermission code="student.create">
      <Button onClick={() => setOuvert(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un élève
      </Button>
    </SiPermission>
  );
  return (
    <CorpsPage>
      <EntetePage titre="Élèves" actions={ajouter} />
      <TableauListe
        liste={liste}
        legende="Élèves de l'établissement"
        entite={{ singulier: "élève", pluriel: "élèves" }}
        recherche="Rechercher un élève"
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: [
              { valeur: "active", libelle: "Actif" },
              { valeur: "archived", libelle: "Archivé" },
            ],
          },
        ]}
        cle={(eleve) => eleve.id}
        href={(eleve) => `/eleves/${eleve.id}`}
        colonnes={[
          {
            cle: "last_name",
            titre: "Nom",
            triable: true,
            rendu: (e) => `${e.last_name} ${e.first_name}`,
          },
          { cle: "matricule", titre: "Matricule", rendu: (e) => e.matricule },
        ]}
        vide={
          <EmptyState title="Aucun élève n'est encore inscrit." action={ajouter} />
        }
      />
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Ajouter un élève">
          <FormulaireEleve surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}

const KABEYA: Eleve = {
  id: "e-1",
  last_name: "KABEYA",
  first_name: "Ruth",
  matricule: "2026-0001",
  status: "active",
};
const page = (items: Eleve[], total = items.length) => ({
  corps: { items, page: 1, page_size: 25, total },
});

afterEach(() => vi.unstubAllGlobals());

describe("écran type (liste et formulaire)", () => {
  it("charge la page de l'année en cours et relie chaque ligne à sa fiche", async () => {
    const appels = simulerApi({ "GET /students": page([KABEYA], 60) });
    rendreEcran(<EcranEleves />, { url: "/eleves" });

    const tableau = await screen.findByRole("table", {
      name: "Élèves de l'établissement",
    });
    expect(
      within(tableau).getByRole("link", { name: "KABEYA Ruth" }),
    ).toHaveAttribute("href", "/eleves/e-1");
    expect(screen.getByText("60 élèves")).toBeInTheDocument();
    expect(screen.getByText("Page 1 sur 3")).toBeInTheDocument();
    const { recherche } = appels.mock.calls[0]![0];
    expect(recherche.get("year_id")).toBe("a-2026");
    expect(recherche.get("page_size")).toBe("25");
  });

  it("porte recherche, tri et page dans l'URL et repart de la première page", async () => {
    const user = userEvent.setup();
    simulerApi({ "GET /students": page([KABEYA], 60) });
    rendreEcran(<EcranEleves />, { url: "/eleves" });
    await screen.findByText("Page 1 sur 3");

    await user.click(screen.getByRole("button", { name: "Suivant" }));
    expect(window.location.search).toBe("?page=2");

    await user.type(screen.getByRole("searchbox"), "Kab");
    await waitFor(() => expect(window.location.search).toBe("?q=Kab"));

    await user.click(screen.getByRole("button", { name: "Nom" }));
    expect(window.location.search).toBe("?q=Kab&sort=last_name");
    await user.click(screen.getByRole("button", { name: "Nom" }));
    expect(window.location.search).toBe("?q=Kab&sort=-last_name");

    await user.click(screen.getByRole("button", { name: "Effacer" }));
    expect(window.location.search).toBe("?sort=-last_name");
  });

  it("propose la première action quand la liste est vide, selon la permission", async () => {
    simulerApi({ "GET /students": page([]) });
    const { unmount } = rendreEcran(<EcranEleves />, { url: "/eleves" });
    expect(
      await screen.findByText("Aucun élève n'est encore inscrit."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un élève" }),
    ).not.toBeInTheDocument();
    unmount();

    rendreEcran(<EcranEleves />, {
      url: "/eleves",
      session: { permissions: ["student.create"] },
    });
    expect(
      (await screen.findAllByRole("button", { name: "Ajouter un élève" }))
        .length,
    ).toBeGreaterThan(0);
  });

  it("valide la saisie, rattache les erreurs de l'API aux champs puis relit la liste", async () => {
    const user = userEvent.setup();
    let refus = true;
    const appels = simulerApi({
      "GET /students": page([KABEYA]),
      "POST /students": () =>
        refus
          ? {
              statut: 422,
              corps: {
                code: "VALIDATION_ERROR",
                message: "Certaines informations sont invalides.",
                details: ["matricule : Ce matricule est déjà attribué."],
                request_id: "req_42",
              },
            }
          : { statut: 201, corps: KABEYA },
    });
    allerA("/eleves");
    rendreEcran(<EcranEleves />, {
      session: { permissions: ["student.create"] },
    });
    await screen.findByRole("table");
    await user.click(screen.getByRole("button", { name: "Ajouter un élève" }));

    const dialogue = await screen.findByRole("dialog", {
      name: "Ajouter un élève",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer l'élève" }),
    );
    expect(
      await within(dialogue).findByText("3 champs sont à corriger."),
    ).toBeInTheDocument();
    expect(within(dialogue).getByLabelText("Nom")).toHaveAccessibleDescription(
      "Indiquez le nom de l'élève.",
    );

    await user.type(within(dialogue).getByLabelText("Nom"), "KABEYA");
    await user.type(within(dialogue).getByLabelText("Prénom"), "Ruth");
    await user.click(within(dialogue).getByLabelText("Sexe"));
    await user.click(await screen.findByRole("option", { name: "Féminin" }));
    await user.type(
      within(dialogue).getByLabelText(/Matricule/),
      "2026-0001",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer l'élève" }),
    );
    await waitFor(() =>
      expect(
        within(dialogue).getByLabelText(/Matricule/),
      ).toHaveAccessibleDescription("Ce matricule est déjà attribué."),
    );
    // La saisie est conservée après un refus.
    expect(within(dialogue).getByLabelText("Nom")).toHaveValue("KABEYA");

    refus = false;
    const lecturesAvant = appels.mock.calls.filter(
      ([appel]) => appel.methode === "GET",
    ).length;
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer l'élève" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.filter(
      ([appel]) => appel.methode === "POST",
    );
    expect(envoi.at(-1)![0].corps).toEqual({
      last_name: "KABEYA",
      first_name: "Ruth",
      sex: "F",
      matricule: "2026-0001",
    });
    await waitFor(() =>
      expect(
        appels.mock.calls.filter(([appel]) => appel.methode === "GET").length,
      ).toBeGreaterThan(lecturesAvant),
    );
  });
});
