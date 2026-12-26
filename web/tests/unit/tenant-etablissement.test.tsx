/** Identité, campus et numérotations (UX-SET-04, US-06-01, 02 et 09). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranEtablissement } from "@/features/tenant/etablissement";
import { EcranIdentite } from "@/features/tenant/identite";
import { formaterNumero } from "@/features/tenant/numerotations";
import type { CampusEcole, Ecole, Numerotation } from "@/features/tenant/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { routeur } from "../aide/navigation";

const ECOLE: Ecole = {
  id: "s-1",
  name: "Institut Lumière",
  legal_name: null,
  school_code: "KIN-0421",
  approval_number: null,
  education_province: "Kinshasa-Lukunga",
  district: null,
  commune: "Gombe",
  address: "12, avenue des Écoles",
  phone: "+243 81 234 5678",
  email: "direction@lumiere.test",
  motto: "Savoir et servir",
  base_currency: "USD",
  base_currency_editable: true,
  logo: null,
  signature: null,
  version: 3,
};

const GOMBE: CampusEcole = {
  id: "c-1",
  code: "GOMBE",
  name: "Site de la Gombe",
  address: null,
  phone: null,
  is_main: true,
  active: true,
  class_count: 4,
  version: 1,
};
const LIMETE: CampusEcole = {
  ...GOMBE,
  id: "c-2",
  code: "LIM",
  name: "Site de Limete",
  is_main: false,
  class_count: 2,
};

const ELEVES: Numerotation = {
  document_type: "student",
  label: "Matricules des élèves",
  prefix: "ELV",
  padding: 5,
  per_year: true,
  example: "ELV-2026-00043",
  last_number: 42,
  next_yearly: 43,
  next_continuous: 1,
  issued_count: 42,
  version: 0,
};

const GESTION = { permissions: ["tenant.settings.read", "tenant.settings.update"] };

function api(partiel: ReponsesApi = {}) {
  return simulerApi({
    "GET /school": { corps: ECOLE },
    "GET /school/campuses": { corps: { items: [GOMBE, LIMETE] } },
    "GET /school/numbering": { corps: { items: [ELEVES] } },
    "GET /tenant/ownership": { corps: { ownership: null } },
    ...partiel,
  });
}

const envois = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode === methode);

const conflit = {
  statut: 409,
  corps: {
    code: "VERSION_CONFLICT",
    message: "Cet élément a été modifié entre-temps.",
    details: [],
    request_id: "req_9",
  },
};

afterEach(() => vi.unstubAllGlobals());

describe("établissement", () => {
  it("présente l'identité, les campus et les numérotations", async () => {
    api();
    rendreEcran(<EcranEtablissement />, {
      url: "/configuration/etablissement",
      session: GESTION,
    });
    expect(
      await screen.findByRole("link", { name: "Modifier l'identité" }),
    ).toHaveAttribute("href", "/configuration/etablissement/identite");
    expect(screen.getByText("Kinshasa-Lukunga")).toBeInTheDocument();
    expect(screen.getAllByText("Non renseigné").length).toBeGreaterThan(0);
    const campus = await screen.findByRole("table", {
      name: "Campus de l'établissement",
    });
    expect(within(campus).getByText("Principal")).toBeInTheDocument();
    const numeros = await screen.findByRole("table", {
      name: "Numérotations des documents",
    });
    expect(within(numeros).getByText("ELV-2026-00043")).toBeInTheDocument();
  });

  it("dit comment se fixe le taux de change, et y mène qui s'en charge", async () => {
    api({ "GET /school/campuses": { corps: { items: [GOMBE] } } });
    const { unmount } = rendreEcran(<EcranEtablissement />, {
      url: "/configuration/etablissement",
      session: {
        permissions: [...GESTION.permissions, "exchange_rate.manage"],
      },
    });
    const mode = await screen.findByText(/Saisi, puis validé par l'école/);
    expect(
      within(mode).getByRole("link", { name: "Voir les taux" }),
    ).toHaveAttribute("href", "/finances/taux");
    // Une école sur un seul site n'a rien à régler.
    expect(
      screen.getByText(/Sur un seul site, il n'y a rien à faire/),
    ).toBeInTheDocument();
    unmount();
    rendreEcran(<EcranEtablissement />, {
      url: "/configuration/etablissement",
      session: GESTION,
    });
    await screen.findByText(/Saisi, puis validé par l'école/);
    expect(screen.queryByRole("link", { name: "Voir les taux" })).toBeNull();
  });

  it("se consulte sans action pour un rôle en lecture seule", async () => {
    api();
    rendreEcran(<EcranEtablissement />, {
      url: "/configuration/etablissement",
      session: { permissions: ["tenant.settings.read"] },
    });
    await screen.findByRole("table", { name: "Campus de l'établissement" });
    await screen.findByRole("table", { name: "Numérotations des documents" });
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Modifier l'identité" }),
    ).not.toBeInTheDocument();
  });

  it("ajoute un campus avec son code en majuscules", async () => {
    const user = userEvent.setup();
    const appels = api({
      "POST /school/campuses": { statut: 201, corps: LIMETE },
    });
    rendreEcran(<EcranEtablissement />, { session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un campus" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un campus",
    });
    await user.click(
      within(feuille).getByRole("button", { name: "Ajouter le campus" }),
    );
    expect(
      await within(feuille).findByText("2 champs sont à corriger."),
    ).toBeInTheDocument();
    await user.type(within(feuille).getByLabelText("Nom"), "Site de Limete");
    await user.type(within(feuille).getByLabelText("Code"), "lim");
    await user.click(
      within(feuille).getByRole("button", { name: "Ajouter le campus" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "POST")[0]?.corps).toEqual({
      name: "Site de Limete",
      code: "LIM",
      address: null,
      phone: null,
    });
  });

  it("explique pourquoi un campus occupé ne se désactive pas", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /school/campuses/c-2": {
        statut: 409,
        corps: {
          code: "CAMPUS_IN_USE",
          message: "2 classes de ce campus sont encore en service.",
          details: [],
        },
      },
    });
    rendreEcran(<EcranEtablissement />, { session: GESTION });
    const [menu] = await screen.findAllByRole("button", {
      name: "Actions pour Site de Limete",
    });
    await user.click(menu!);
    await user.click(await screen.findByRole("menuitem", { name: "Désactiver" }));
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Désactiver Site de Limete ?",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Désactiver le campus" }),
    );
    expect(
      await within(dialogue).findByText(
        "2 classes de ce campus sont encore en service.",
      ),
    ).toBeInTheDocument();
    expect(envois(appels, "PUT")[0]?.corps).toMatchObject({
      code: "LIM",
      active: false,
      version: 1,
    });
  });

  it("montre le prochain numéro pendant la saisie du format", async () => {
    const user = userEvent.setup();
    const appels = api({
      "PUT /school/numbering": { corps: { items: [ELEVES] } },
    });
    rendreEcran(<EcranEtablissement />, { session: GESTION });
    const [modifier] = await screen.findAllByRole("button", {
      name: "Modifier le format : Matricules des élèves",
    });
    await user.click(modifier!);
    const feuille = await screen.findByRole("dialog", {
      name: "Matricules des élèves",
    });
    expect(feuille).toHaveTextContent(
      "Les 42 numéros déjà attribués gardent leur format.",
    );
    const prefixe = within(feuille).getByLabelText("Préfixe");
    await user.clear(prefixe);
    await user.type(prefixe, "il");
    expect(within(feuille).getByText("IL-2026-00043")).toBeInTheDocument();
    // La séquence continue est distincte : son prochain rang vient de l'API.
    await user.click(
      within(feuille).getByRole("switch", { name: "Recommencer chaque année" }),
    );
    expect(within(feuille).getByText("IL-00001")).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le format" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "PUT")[0]?.corps).toEqual({
      items: [
        {
          document_type: "student",
          prefix: "IL",
          padding: 5,
          per_year: false,
          version: 0,
        },
      ],
    });
  });

  it("met en forme les numéros comme la base", () => {
    expect(formaterNumero("ELV", "2026", 5, 42)).toBe("ELV-2026-00042");
    expect(formaterNumero("EMP", null, 3, 7)).toBe("EMP-007");
    expect(formaterNumero("REC", "2026", 3, 12345)).toBe("REC-2026-12345");
  });
});

describe("identité de l'établissement", () => {
  const url = "/configuration/etablissement/identite";

  it("envoie la version lue et revient à la fiche", async () => {
    const user = userEvent.setup();
    const appels = api({ "PUT /school": { corps: { ...ECOLE, version: 4 } } });
    rendreEcran(<EcranIdentite />, { url, session: GESTION });
    const nom = await screen.findByLabelText("Nom de l'école");
    expect(nom).toHaveValue("Institut Lumière");
    await user.clear(nom);
    await user.type(nom, "Complexe Lumière");
    await user.clear(screen.getByLabelText(/^Commune/));
    await user.click(
      screen.getByRole("button", { name: "Enregistrer l'identité" }),
    );
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/configuration/etablissement"),
    );
    expect(envois(appels, "PUT")[0]?.corps).toMatchObject({
      name: "Complexe Lumière",
      commune: null,
      base_currency: "USD",
      version: 3,
    });
  });

  it("rattache les refus de l'API à leur champ", async () => {
    const user = userEvent.setup();
    api({
      "PUT /school": {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "Certaines informations sont invalides.",
          details: ["phone : Indiquez un numéro de téléphone valide."],
        },
      },
    });
    rendreEcran(<EcranIdentite />, { url, session: GESTION });
    await screen.findByLabelText("Nom de l'école");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer l'identité" }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText(/^Téléphone/)).toHaveAccessibleDescription(
        "Indiquez un numéro de téléphone valide.",
      ),
    );
  });

  it("propose de charger la version actuelle après une écriture concurrente", async () => {
    const user = userEvent.setup();
    let version = 3;
    api({
      "GET /school": () => ({
        corps: { ...ECOLE, version, motto: version === 3 ? "Avant" : "Après" },
      }),
      "PUT /school": conflit,
    });
    rendreEcran(<EcranIdentite />, { url, session: GESTION });
    expect(await screen.findByLabelText(/^Devise de l'école/)).toHaveValue(
      "Avant",
    );
    await user.click(
      screen.getByRole("button", { name: "Enregistrer l'identité" }),
    );
    version = 4;
    await user.click(
      await screen.findByRole("button", { name: "Charger la version actuelle" }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText(/^Devise de l'école/)).toHaveValue("Après"),
    );
  });

  it("n'ouvre pas le formulaire à un rôle en lecture seule", () => {
    const appels = api();
    rendreEcran(<EcranIdentite />, {
      url,
      session: { permissions: ["tenant.settings.read"] },
    });
    expect(
      screen.getByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });

  it("fige la monnaie après la première opération financière", async () => {
    api({
      "GET /school": { corps: { ...ECOLE, base_currency_editable: false } },
    });
    rendreEcran(<EcranIdentite />, { url, session: GESTION });
    expect(await screen.findByLabelText("Monnaie de référence")).toBeDisabled();
    expect(
      screen.getByText(/des opérations financières sont déjà enregistrées/),
    ).toBeInTheDocument();
  });
});

describe("statut de l'école (FR-IAM-007)", () => {
  it("se dit une fois, puis s'enregistre avec ce qu'on avait lu", async () => {
    let actuel: string | null = null;
    const appels = api({
      "GET /tenant/ownership": () => ({ corps: { ownership: actuel } }),
      "PUT /tenant/ownership": ({ corps }) => {
        actuel = (corps as { ownership: string }).ownership;
        return { corps: { ownership: actuel } };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<EcranEtablissement />, { session: GESTION });
    const groupe = await screen.findByRole("radiogroup", {
      name: "Statut de l'école",
    });
    // Rien de supposé tant que l'école n'a rien dit.
    for (const choix of within(groupe).getAllByRole("radio")) {
      expect(choix).not.toBeChecked();
    }
    expect(
      screen.queryByRole("button", { name: "Enregistrer le statut" }),
    ).not.toBeInTheDocument();
    await user.click(within(groupe).getByRole("radio", { name: "Publique" }));
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le statut" }),
    );
    await waitFor(() =>
      expect(envois(appels, "PUT").map(({ corps }) => corps)).toEqual([
        { ownership: "public", previous: null },
      ]),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Enregistrer le statut" }),
      ).not.toBeInTheDocument(),
    );
    expect(within(groupe).getByRole("radio", { name: "Publique" })).toBeChecked();
  });

  it("montre le statut actuel quand quelqu'un l'a changé entre-temps", async () => {
    let actuel = "private";
    api({
      "GET /tenant/ownership": () => ({ corps: { ownership: actuel } }),
      "PUT /tenant/ownership": () => {
        actuel = "subsidized";
        return {
          statut: 409,
          corps: { code: "VERSION_CONFLICT", message: "Périmé.", details: [] },
        };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<EcranEtablissement />, { session: GESTION });
    await user.click(await screen.findByRole("radio", { name: "Publique" }));
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le statut" }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Voir le statut actuel" }),
    );
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "Conventionnée" })).toBeChecked(),
    );
  });

  it("se lit sans se changer par qui ne règle pas l'école", async () => {
    api({ "GET /tenant/ownership": { corps: { ownership: "private" } } });
    rendreEcran(<EcranEtablissement />, {
      session: { permissions: ["tenant.settings.read"] },
    });
    expect(await screen.findByText("Privée")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });
});
