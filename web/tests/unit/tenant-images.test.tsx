/** Logo et signature de l'école (US-06-01) : dépôt, refus, retrait, capsule. */

import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SelecteurContexte } from "@/components/shell/selecteur-contexte";
import { EcranIdentite } from "@/features/tenant/identite";
import type { Ecole } from "@/features/tenant/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const ECOLE: Ecole = {
  id: "s-1",
  name: "Institut Lumière",
  legal_name: null,
  school_code: null,
  approval_number: null,
  education_province: null,
  district: null,
  commune: "Gombe",
  address: null,
  phone: null,
  email: null,
  motto: null,
  base_currency: "USD",
  base_currency_editable: true,
  logo: null,
  signature: null,
  version: 3,
};
const ILLUSTREE: Ecole = {
  ...ECOLE,
  logo: { id: "img-1", width: 400, height: 400 },
  signature: {
    id: "img-2",
    signatory_name: "Joseph Mbuyi",
    signatory_title: "Préfet des études",
  },
};
const GESTION = {
  permissions: ["tenant.settings.read", "tenant.settings.update"],
};
const url = "/configuration/etablissement/identite";

function ouvrir(ecole: Ecole, partiel: ReponsesApi = {}) {
  const appels = simulerApi({ "GET /school": { corps: ecole }, ...partiel });
  rendreEcran(<EcranIdentite />, { url, session: GESTION });
  return appels;
}

const envois = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode === methode);

const image = (nom = "logo.png", type = "image/png") =>
  new File(["abc"], nom, { type });

async function choisir(fichier: File) {
  // `applyAccept: false` : un glisser-déposer ne filtre pas les types.
  const user = userEvent.setup({ applyAccept: false });
  await user.upload(
    screen.getByLabelText("Choisir une image", { selector: "input" }),
    fichier,
  );
}

afterEach(() => vi.unstubAllGlobals());

describe("logo et signature de l'école", () => {
  it("envoie le logo choisi et montre celui qui est enregistré", async () => {
    const user = userEvent.setup();
    let ecole = ECOLE;
    const appels = ouvrir(ECOLE, {
      "GET /school": () => ({ corps: ecole }),
      "PUT /school/images/logo": () => {
        ecole = { ...ECOLE, logo: ILLUSTREE.logo };
        return { corps: ecole };
      },
    });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter le logo" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter le logo",
    });
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le logo" }),
    );
    expect(
      (await within(feuille).findAllByText("Choisissez une image.")).length,
    ).toBeGreaterThan(0);
    await choisir(image());
    expect(await within(feuille).findByText("logo.png")).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le logo" }),
    );
    const apercu = await screen.findByRole("img", { name: "Logo de l'école" });
    // L'identifiant change l'adresse : jamais l'ancien logo du navigateur.
    expect(apercu).toHaveAttribute("src", "/api/v1/school/images/logo?v=img-1");
    expect(envois(appels, "PUT")[0]?.corps).toEqual({ content_base64: "YWJj" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("garde la saisie de l'identité quand le logo change", async () => {
    const user = userEvent.setup();
    ouvrir(ECOLE, { "PUT /school/images/logo": { corps: ILLUSTREE } });
    const nom = await screen.findByLabelText("Nom de l'école");
    await user.clear(nom);
    await user.type(nom, "Complexe Lumière");
    await user.click(screen.getByRole("button", { name: "Ajouter le logo" }));
    await choisir(image());
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer le logo" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(screen.getByLabelText("Nom de l'école")).toHaveValue(
      "Complexe Lumière",
    );
  });

  it("explique le refus d'un fichier, ici ou par l'API", async () => {
    const user = userEvent.setup();
    const motif = "Cette image mesure 3000 × 900 pixels : 2000 au plus de chaque côté.";
    const appels = ouvrir(ECOLE, {
      "PUT /school/images/logo": {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "Certaines informations sont invalides.",
          details: [`content_base64 : ${motif}`],
        },
      },
    });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter le logo" }),
    );
    await choisir(image("logo.svg", "image/svg+xml"));
    expect(
      await screen.findByText("logo.svg : format non accepté (PNG ou JPEG)."),
    ).toBeInTheDocument();
    await choisir(image());
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le logo" }),
    );
    expect((await screen.findAllByText(motif)).length).toBeGreaterThan(0);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(envois(appels, "PUT")).toHaveLength(1);
  });

  it("corrige le titre du signataire sans redemander l'image", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(ILLUSTREE, {
      "PUT /school/images/signature": { corps: ILLUSTREE },
    });
    expect(
      await screen.findByText("Joseph Mbuyi, Préfet des études"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Modifier la signature" }),
    );
    const titre = await screen.findByLabelText("Fonction");
    await user.clear(titre);
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la signature" }),
    );
    expect(
      (await screen.findAllByText("Indiquez sa fonction.")).length,
    ).toBeGreaterThan(0);
    await user.type(titre, "Chef d'établissement");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la signature" }),
    );
    await waitFor(() =>
      expect(envois(appels, "PUT")[0]?.corps).toEqual({
        signatory_name: "Joseph Mbuyi",
        signatory_title: "Chef d'établissement",
      }),
    );
  });

  it("retire la signature après confirmation", async () => {
    const user = userEvent.setup();
    const appels = ouvrir(ILLUSTREE, {
      "DELETE /school/images/signature": { statut: 204 },
    });
    await user.click(
      await screen.findByRole("button", { name: "Retirer la signature" }),
    );
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Retirer la signature ?",
    });
    expect(dialogue).toHaveTextContent("Ceux déjà émis ne changent pas.");
    expect(envois(appels, "DELETE")).toHaveLength(0);
    await user.click(
      within(dialogue).getByRole("button", { name: "Retirer la signature" }),
    );
    await waitFor(() => expect(envois(appels, "DELETE")).toHaveLength(1));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
  });

  it("attend que l'identité soit enregistrée", async () => {
    ouvrir({ ...ECOLE, id: null, version: 0 });
    expect(
      await screen.findByText(
        "Le logo et la signature s'ajouteront une fois l'identité enregistrée.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter le logo" }),
    ).not.toBeInTheDocument();
  });
});

describe("logo dans la barre latérale", () => {
  const logo = () => document.querySelector("img");

  it("apparaît une fois chargé, sans changer le nom du bouton", () => {
    const appels = simulerApi({});
    rendreEcran(<SelecteurContexte />);
    const bouton = screen.getByRole("button", {
      name: "Contexte de travail : Institut Lumière, Année 2026-2027. Changer",
    });
    expect(logo()).toHaveAttribute("src", "/api/v1/school/images/logo");
    expect(logo()).toHaveAttribute("alt", "");
    expect(logo()).not.toBeVisible();
    fireEvent.load(logo()!);
    expect(logo()).toBeVisible();
    expect(bouton).toContainElement(logo());
    expect(appels).not.toHaveBeenCalled();
  });

  it("ne laisse aucune trace quand l'école n'a pas de logo", () => {
    simulerApi({});
    rendreEcran(<SelecteurContexte />);
    fireEvent.error(logo()!);
    expect(logo()).toBeNull();
  });

  it("suit un logo remplacé sur l'écran de l'identité", async () => {
    simulerApi({ "GET /school": { corps: ILLUSTREE } });
    rendreEcran(
      <>
        <SelecteurContexte />
        <EcranIdentite />
      </>,
      { url, session: GESTION },
    );
    await screen.findByRole("img", { name: "Logo de l'école" });
    expect(logo()).toHaveAttribute("src", "/api/v1/school/images/logo?v=img-1");
  });
});
