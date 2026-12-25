import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ActionsFormulaire,
  ChampMontant,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { z } from "zod";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { RechercheGlobale } from "@/components/shell/recherche-globale";
import { ErreurApi, useInvalider } from "@/lib/api/requetes";
import { rendreEcran, simulerApi } from "../aide/ecran";

afterEach(() => vi.unstubAllGlobals());

const PANNE = {
  statut: 500,
  corps: { code: "INTERNAL_ERROR", message: "Erreur interne.", details: [] },
};
const page = (items: unknown[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

type Eleve = { id: string; nom: string };

function Liste() {
  const liste = useListe<Eleve>("/students", { filtres: ["status"] });
  const relire = useInvalider();
  return (
    <>
      <button onClick={() => void relire("/students")}>Relire</button>
      <TableauListe
        liste={liste}
        legende="Élèves"
        entite={{ singulier: "élève", pluriel: "élèves" }}
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: [{ valeur: "active", libelle: "Actif" }],
          },
        ]}
        colonnes={[{ cle: "nom", titre: "Nom", rendu: ({ nom }) => nom }]}
        cle={({ id }) => id}
      />
    </>
  );
}

describe("lectures", () => {
  it("garde les données d'une relecture échouée, et le dit", async () => {
    const user = userEvent.setup();
    let panne = false;
    simulerApi({
      "GET /students": () => (panne ? PANNE : page([{ id: "e-1", nom: "KABEYA" }])),
    });
    rendreEcran(<Liste />, { url: "/eleves" });
    await screen.findAllByText("KABEYA");

    panne = true;
    await user.click(screen.getByRole("button", { name: "Relire" }));
    expect(await screen.findByText(/L'actualisation a échoué/)).toBeInTheDocument();
    expect(screen.getAllByText("KABEYA").length).toBeGreaterThan(0);

    panne = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() =>
      expect(screen.queryByText(/L'actualisation a échoué/)).not.toBeInTheDocument(),
    );
  });

  it("rend le focus au filtre quand on le retire", async () => {
    const user = userEvent.setup();
    simulerApi({ "GET /students": page([{ id: "e-1", nom: "KABEYA" }]) });
    rendreEcran(<Liste />, { url: "/eleves?status=active" });
    const retirer = await screen.findByRole("button", { name: "Retirer le filtre Statut" });
    retirer.focus();
    await user.keyboard("{Enter}");
    expect(window.location.search).toBe("");
    expect(screen.getByRole("combobox", { name: "Statut" })).toHaveFocus();
  });
});

describe("recherche globale", () => {
  const session = { permissions: ["student.read"] };

  it("distingue une recherche en cours, une panne et l'absence de résultat", async () => {
    const user = userEvent.setup();
    let reponse: () => object = () => PANNE;
    simulerApi({ "GET /students": () => reponse() });
    rendreEcran(<RechercheGlobale />, { url: "/espace", session });
    await user.click(screen.getByRole("button", { name: /Rechercher/ }));
    const dialogue = await screen.findByRole("dialog", { name: "Recherche" });

    await user.type(within(dialogue).getByRole("combobox"), "zzz");
    expect(within(dialogue).getByText("Recherche en cours…")).toBeInTheDocument();
    expect(
      await within(dialogue).findByText("La recherche n'a pas abouti pour : élèves."),
    ).toBeInTheDocument();
    expect(within(dialogue).queryByText(/Aucun résultat/)).not.toBeInTheDocument();

    reponse = () => page([]);
    await user.click(within(dialogue).getByRole("button", { name: "Réessayer" }));
    expect(
      await within(dialogue).findByText(/Aucun résultat pour « zzz »/),
    ).toBeInTheDocument();
  });
});

describe("formulaire", () => {
  function Saisie({ refus }: { refus: ErreurApi }) {
    const formulaire = useFormulaire({
      schema: z.object({ amount_minor: texteRequis("Indiquez le montant.") }),
      valeurs: { amount_minor: "10" },
    });
    return (
      <Formulaire formulaire={formulaire} surEnvoi={() => Promise.reject(refus)}>
        <ChampMontant nom="amount_minor" libelle="Montant" devise="CDF" />
        <ActionsFormulaire libelle="Enregistrer" libelleEnCours="Enregistrement…" />
      </Formulaire>
    );
  }
  const refuser = (code: string, message: string, details: string[]) =>
    new ErreurApi({ statut: 422, code, message, details });

  it("lit la devise avec le montant et n'écrit qu'une fois un refus placé sous son champ", async () => {
    const user = userEvent.setup();
    simulerApi({});
    const { unmount } = rendreEcran(
      <Saisie
        refus={refuser("VALIDATION_ERROR", "Certaines informations sont invalides.", [
          "amount_minor : Le montant dépasse le solde.",
        ])}
      />,
    );
    expect(await screen.findByLabelText("Montant")).toHaveAccessibleDescription("CDF");
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    expect(await screen.findByText("Un champ est à corriger.")).toBeInTheDocument();
    expect(
      screen.queryByText("Certaines informations sont invalides."),
    ).not.toBeInTheDocument();
    unmount();

    rendreEcran(<Saisie refus={refuser("CASH_SESSION_CLOSED", "La caisse est fermée.", [])} />);
    await user.click(await screen.findByRole("button", { name: "Enregistrer" }));
    expect(await screen.findByText("La caisse est fermée.")).toBeInTheDocument();
  });
});
