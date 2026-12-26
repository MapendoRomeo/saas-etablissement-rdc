import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ReglagesBulletins } from "@/features/reportcard/reglages-bulletins";
import type { Modele } from "@/features/reportcard/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { modele } from "./reportcard-donnees";

function rendre(initial: Modele) {
  const appels = simulerApi({
    "GET /report-cards/template": { corps: initial },
    "PUT /report-cards/template": { corps: { ...initial, version: 5 } },
  });
  rendreEcran(<ReglagesBulletins />, {
    url: "/configuration/bulletins",
    session: { permissions: ["reportcard.template.manage"] },
  });
  return () =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.methode === "PUT");
}

afterEach(() => vi.unstubAllGlobals());

describe("réglages du modèle de bulletin", () => {
  it("enregistre l'échelle, le signataire et la version lue", async () => {
    const user = userEvent.setup();
    const envois = rendre(modele());
    const signataire = await screen.findByLabelText("Fonction du signataire");
    await user.clear(signataire);
    await user.type(signataire, "Le Directeur");
    await user.click(
      screen.getAllByRole("button", { name: "Ajouter un échelon" })[0]!,
    );
    await user.type(screen.getByLabelText("Code 1"), "B");
    await user.type(screen.getByLabelText("Libellé 1"), "Bonne");
    await user.click(screen.getByLabelText("Afficher la place de l'élève"));
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      annual_aggregation: "annual_weighted_percentage",
      version: 4,
      settings: {
        head_title: "Le Directeur",
        head_name: null,
        show_rank: false,
        conduct_scale: [{ code: "B", label: "Bonne" }],
        application_scale: [],
      },
    });
  });

  it("règle les cours sans note, le paysage de l'année et le code QR", async () => {
    const user = userEvent.setup();
    const envois = rendre(modele());
    await user.click(
      await screen.findByLabelText("Cours obligatoire sans aucune note"),
    );
    await user.click(
      await screen.findByRole("option", {
        name: "Refuser la publication du bulletin",
      }),
    );
    await user.click(screen.getByLabelText("Synthèse annuelle en paysage"));
    const code = screen.getByLabelText("Code QR de vérification");
    expect(code, "activé par défaut").toBeChecked();
    await user.click(code);
    const photo = screen.getByLabelText("Photo de l'élève");
    expect(photo, "seulement si l'école le veut").not.toBeChecked();
    await user.click(photo);
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      settings: {
        ungraded_subjects: "block",
        annual_landscape: true,
        verification_code: false,
        student_photo: true,
      },
    });
  });

  it("refuse deux échelons de même code avant tout envoi", async () => {
    const user = userEvent.setup();
    const envois = rendre(
      modele({
        settings: {
          ...modele().settings,
          conduct_scale: [
            { code: "B", label: "Bonne" },
            { code: "TB", label: "Très bonne" },
          ],
        },
      }),
    );
    const second = await screen.findByLabelText("Code 2");
    await user.clear(second);
    await user.type(second, "b");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le modèle" }),
    );
    await waitFor(() =>
      expect(second).toHaveAccessibleDescription(
        "Ce code est déjà utilisé.",
      ),
    );
    expect(envois()).toHaveLength(0);
  });

  it("prévient qu'un modèle déjà publié donnera une nouvelle version", async () => {
    rendre(modele({ used_at: "2026-12-20T10:00:00Z", template_version: 2 }));
    expect(
      await screen.findByText("Des bulletins publiés utilisent la version 2."),
    ).toBeInTheDocument();
    expect(screen.getByText(/crée la version 3/)).toBeInTheDocument();
  });
});
