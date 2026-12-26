import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SOUS_LE_NOM } from "@/components/patterns/tableau";
import { ContenuBarreLaterale } from "@/components/shell/barre-laterale";
import type { Demande } from "@/features/demandes/donnees";
import { EcranDemandes } from "@/features/demandes/ecran-demandes";
import { FicheDemande } from "@/features/demandes/fiche-demande";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { routeur } from "../aide/navigation";

const DEMANDE: Demande = {
  id: "d-1",
  reference: "K7QM-2XRT",
  school_name: "École du Lac",
  levels: ["primaire", "secondaire"],
  province: "Sud-Kivu",
  city: "Bukavu",
  address: "12, avenue des Palmiers",
  student_estimate: 1250,
  contact_name: "Aline Mapendo",
  contact_role: "Directrice",
  contact_email: "aline@ecole.example",
  contact_phone: "0812 345 678",
  message: null,
  exchanges: [],
  status: "received",
  decision_reason: null,
  decided_by: null,
  decided_at: null,
  tenant_id: null,
  submitted_at: "2026-12-20T09:00:00Z",
  version: 1,
  possible_duplicates: [],
  erased_on: null,
};
const DECIDEE = {
  decided_by: { user_id: "u-1", label: "agent@plateforme.test" },
  decided_at: "2026-12-24T09:00:00Z",
  version: 2,
};
const AGENT = { platform_permissions: ["saas.tenant.read", "saas.tenant.approve"] };
const LISTE = "GET /platform/applications";
const FICHE = "GET /platform/applications/d-1";
const A_CONFIRMER = {
  statut: 401,
  corps: { code: "STEP_UP_REQUIRED", message: "À confirmer.", details: [] },
};

const page = (items: Demande[], total = items.length) => ({
  corps: { items, page: 1, page_size: 25, total },
});

afterEach(() => vi.unstubAllGlobals());

/** L'API réclame une identité confirmée avant chaque décision, puis répond. */
function apiQuiConfirme(
  geste: string,
  reponse: () => { statut?: number; corps?: unknown },
  autres: ReponsesApi,
) {
  let confirmee = false;
  return simulerApi({
    ...autres,
    [`POST /platform/applications/d-1/${geste}`]: () =>
      confirmee ? reponse() : A_CONFIRMER,
    "POST /api/auth/step-up": () => {
      confirmee = true;
      return { corps: { verified: true, expires_in: 300 } };
    },
  });
}

async function confirmer(user: ReturnType<typeof userEvent.setup>) {
  const dialogue = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
  await user.type(within(dialogue).getByLabelText(/Mot de passe/), "secret-de-test");
  await user.click(within(dialogue).getByRole("button", { name: "Confirmer" }));
}

const ouvrirFiche = (session: Parameters<typeof rendreEcran>[1] = { session: AGENT }) =>
  rendreEcran(<FicheDemande id="d-1" />, { url: "/plateforme/demandes/d-1", ...session });

describe("demandes d'inscription, côté plateforme", () => {
  it("compte dans le menu celles qui restent à traiter", async () => {
    const appels = simulerApi({ [LISTE]: page([DEMANDE], 12) });
    rendreEcran(<ContenuBarreLaterale />, { url: "/plateforme/demandes", session: AGENT });
    const entree = await screen.findByRole("link", { name: /^Demandes ?\(12 à traiter\)$/ });
    expect(entree).toHaveAttribute("href", "/plateforme/demandes");
    expect(entree).toHaveAttribute("aria-current", "page");
    const [{ recherche }] = appels.mock.calls[0]!;
    expect(Object.fromEntries(recherche)).toEqual({ status: "received", page_size: "1" });
  });

  it("n'affiche pas zéro, ni l'entrée à qui ne lit pas les établissements", async () => {
    const appels = simulerApi({ [LISTE]: page([]) });
    const { unmount } = rendreEcran(<ContenuBarreLaterale />, {
      url: "/plateforme/demandes",
      session: AGENT,
    });
    await waitFor(() => expect(appels).toHaveBeenCalled());
    expect(screen.getByRole("link", { name: "Demandes" })).toBeInTheDocument();
    unmount();
    appels.mockClear();
    rendreEcran(<ContenuBarreLaterale />, {
      url: "/plateforme/factures",
      session: { platform_permissions: ["saas.billing.read", "saas.plan.manage"] },
    });
    expect(screen.queryByRole("link", { name: /^Demandes/ })).toBeNull();
    expect(appels).not.toHaveBeenCalled();
  });

  it("liste les demandes, signale un doublon et filtre par statut", async () => {
    const user = userEvent.setup();
    const doublon = {
      kind: "school" as const,
      id: "t-9",
      name: "École du Lac",
      status: "active",
      same_name: true,
      same_email: false,
    };
    const appels = simulerApi({
      [LISTE]: page([
        { ...DEMANDE, possible_duplicates: [doublon] },
        { ...DEMANDE, id: "d-2", school_name: "Collège Uhuru", status: "refused" },
      ]),
    });
    rendreEcran(<EcranDemandes />, { url: "/plateforme/demandes", session: AGENT });
    const tableau = await screen.findByRole("table", { name: "Demandes d'inscription" });
    const [, premiere, seconde] = within(tableau).getAllByRole("row");
    // Au téléphone, la ville s'aligne sur le nom de l'école, pas sous sa pastille.
    expect(tableau.closest("[data-slot='tableau']")).toHaveClass(SOUS_LE_NOM);
    expect(premiere).toHaveTextContent("École du Lac");
    expect(premiere).toHaveTextContent("Doublon probable");
    expect(premiere).toHaveTextContent("Bukavu, Sud-Kivu");
    expect(premiere).toHaveTextContent("Aline Mapendo");
    expect(premiere).toHaveTextContent("20/12/2026");
    expect(premiere).toHaveTextContent("À traiter");
    expect(seconde).toHaveTextContent("Refusée");
    expect(seconde).not.toHaveTextContent("Doublon probable");
    expect(within(premiere!).getByRole("link")).toHaveAttribute(
      "href",
      "/plateforme/demandes/d-1",
    );
    await user.click(screen.getByRole("combobox", { name: /Statut/ }));
    await user.click(await screen.findByRole("option", { name: "En attente" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("status")).toBe("on_hold"),
    );
  });

  it("se trie par l'en-tête de ses colonnes", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ [LISTE]: page([DEMANDE]) });
    rendreEcran(<EcranDemandes />, { url: "/plateforme/demandes", session: AGENT });
    await screen.findByRole("table", { name: "Demandes d'inscription" });
    // Sans tri demandé, l'ordre est celui de l'API : à traiter d'abord.
    expect(appels.mock.calls[0]![0].recherche.get("sort")).toBeNull();
    for (const [colonne, champ] of [
      ["École", "school_name"],
      ["Ville", "city"],
      ["Élèves", "student_estimate"],
      ["Reçue le", "submitted_at"],
      ["Statut", "status"],
    ]) {
      const entete = () => screen.getByRole("columnheader", { name: new RegExp(`^${colonne}`) });
      for (const [tri, sens] of [
        [champ, "ascending"],
        [`-${champ}`, "descending"],
      ]) {
        await user.click(within(entete()).getByRole("button"));
        await waitFor(() =>
          expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toBe(tri),
        );
        await waitFor(() => expect(entete()).toHaveAttribute("aria-sort", sens));
      }
    }
  });

  it("dit d'où viendront les demandes quand il n'y en a pas", async () => {
    simulerApi({ [LISTE]: page([]) });
    rendreEcran(<EcranDemandes />, { url: "/plateforme/demandes", session: AGENT });
    expect(await screen.findByText("Aucune demande d'inscription.")).toBeInTheDocument();
  });

  it("montre tout ce qui a été déclaré, et ce qui lui ressemble", async () => {
    simulerApi({
      [FICHE]: {
        corps: {
          ...DEMANDE,
          possible_duplicates: [
            {
              kind: "school",
              id: "t-9",
              name: "Ecole du lac",
              status: "active",
              same_name: true,
              same_email: true,
            },
            {
              kind: "application",
              id: "d-7",
              name: "Institut du Lac",
              status: "refused",
              same_name: false,
              same_email: true,
            },
          ],
        },
      },
    });
    ouvrirFiche();
    expect(
      await screen.findByRole("heading", { level: 1, name: "École du Lac" }),
    ).toBeInTheDocument();
    for (const texte of [
      "K7QM-2XRT",
      "Primaire, Secondaire",
      /^1\s250$/,
      "Bukavu, Sud-Kivu",
      "12, avenue des Palmiers",
      "Aline Mapendo",
      "Directrice",
    ]) {
      expect(screen.getByText(texte)).toBeInTheDocument();
    }
    expect(screen.getByRole("link", { name: "aline@ecole.example" })).toHaveAttribute(
      "href",
      "mailto:aline@ecole.example",
    );
    expect(screen.getByRole("link", { name: "0812 345 678" })).toHaveAttribute(
      "href",
      "tel:0812345678",
    );
    const alerte = screen.getByText("Doublon probable").closest<HTMLElement>("[role=status]")!;
    expect(within(alerte).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "Établissement Ecole du lac (actif) : même nom et même adresse e-mail.",
      "Demande Institut du Lac (refusée) : même adresse e-mail.",
    ]);
    expect(within(alerte).getByRole("link", { name: "Institut du Lac" })).toHaveAttribute(
      "href",
      "/plateforme/demandes/d-7",
    );
    expect(within(alerte).getByRole("link", { name: "Ecole du lac" })).toHaveAttribute(
      "href",
      "/plateforme/etablissements/t-9",
    );
  });

  it("montre ce que la personne a ajouté, puis répondu", async () => {
    const REPONDUE: Demande = {
      ...DEMANDE,
      version: 3,
      message: "Ouverture en mai.\nMerci.",
      exchanges: [
        {
          question: "Quel est votre numéro d'agrément ?",
          answer: "Agrément 114.",
          answered_at: "2026-12-25T09:00:00Z",
        },
        {
          question: "Et votre commune ?",
          answer: "Ibanda",
          answered_at: "2026-12-26T09:00:00Z",
        },
      ],
    };
    simulerApi({
      [LISTE]: page([REPONDUE, { ...REPONDUE, id: "d-2", status: "accepted" }]),
      [FICHE]: { corps: REPONDUE },
    });
    const { unmount } = rendreEcran(<EcranDemandes />, {
      url: "/plateforme/demandes",
      session: AGENT,
    });
    // Seule une demande à traiter le signale : tranchée, sa réponse a été lue.
    const tableau = await screen.findByRole("table", { name: "Demandes d'inscription" });
    expect(within(tableau).getAllByText("A répondu")).toHaveLength(1);
    unmount();

    ouvrirFiche();
    const titre = await screen.findByRole("heading", { name: "Ce que dit le responsable" });
    const reponses = titre.closest("section")!;
    expect(
      within(reponses)
        .getAllByRole("definition")
        .map((definition) => definition.textContent),
    ).toEqual([
      "Ouverture en mai.\nMerci.",
      "Quel est votre numéro d'agrément ?Agrément 114.",
      "Et votre commune ?Ibanda",
    ]);
  });

  it("n'offre aucun geste sans le droit de décider, ni sur une demande tranchée", async () => {
    simulerApi({ [FICHE]: { corps: DEMANDE } });
    const { unmount } = ouvrirFiche({
      session: { platform_permissions: ["saas.tenant.read"] },
    });
    await screen.findByRole("heading", { level: 1, name: "École du Lac" });
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByText("Ce que dit le responsable")).toBeNull();
    unmount();

    simulerApi({
      [FICHE]: {
        corps: {
          ...DEMANDE,
          ...DECIDEE,
          status: "refused",
          decision_reason: "Hors du pays",
          erased_on: "2027-03-24",
        },
      },
    });
    const { unmount: fermer } = ouvrirFiche();
    expect(await screen.findByText("Hors du pays")).toBeInTheDocument();
    expect(screen.getByText("agent@plateforme.test")).toBeInTheDocument();
    expect(screen.getByText("Cette demande s'efface le 24/03/2027.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
    fermer();

    // En attente, elle ne s'efface que si personne ne répond.
    simulerApi({
      [FICHE]: {
        corps: {
          ...DEMANDE,
          ...DECIDEE,
          status: "on_hold",
          decision_reason: "Agrément ?",
          erased_on: "2027-03-24",
        },
      },
    });
    ouvrirFiche();
    expect(
      await screen.findByText("Sans réponse, cette demande s'efface le 24/03/2027."),
    ).toBeInTheDocument();
  });

  it("accepte : l'école est créée, son responsable invité, et il reste à l'ouvrir", async () => {
    const user = userEvent.setup();
    let acceptee = false;
    const appels = apiQuiConfirme(
      "accept",
      () => {
        acceptee = true;
        return {
          statut: 201,
          corps: {
            tenant: {
              id: "t-9",
              code: "ecole-du-lac",
              name: "École du Lac",
              status: "configuration",
              establishment_type: "mixte",
              country: "CD",
              domain: "ecole-du-lac.cd",
            },
            invitation: {
              id: "i-1",
              tenant_id: "t-9",
              email: "aline@ecole.example",
              role_code: "PROMOTEUR",
              expires_at: "2026-12-28T09:00:00Z",
              status: "pending",
              is_initial_admin: true,
            },
            invitation_email_sent: true,
            application: { ...DEMANDE, ...DECIDEE, status: "accepted", tenant_id: "t-9" },
            email_sent: true,
          },
        };
      },
      {
        [FICHE]: () => ({
          corps: acceptee
            ? { ...DEMANDE, ...DECIDEE, status: "accepted", tenant_id: "t-9" }
            : DEMANDE,
        }),
      },
    );
    ouvrirFiche();
    await user.click(await screen.findByRole("button", { name: "Accepter" }));
    const panneau = await screen.findByRole("dialog", { name: "Accepter la demande" });
    expect(panneau).toHaveTextContent("aline@ecole.example");
    const valider = within(panneau).getByRole("button", { name: "Accepter et créer l'école" });
    await user.click(valider);
    expect(within(panneau).getByLabelText("Domaine")).toHaveAccessibleDescription(
      "Indiquez le domaine de l'école.",
    );
    await user.type(within(panneau).getByLabelText("Domaine"), "ecole-du-lac.cd");
    await user.click(valider);
    await confirmer(user);

    expect(await screen.findByText("École du Lac est créé.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ouvrir l'établissement" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Accepter" })).toBeNull(),
    );
    expect(screen.getByRole("link", { name: "Voir l'établissement" })).toHaveAttribute(
      "href",
      "/plateforme/etablissements/t-9",
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ chemin }) => chemin.endsWith("/accept"));
    expect(envois).toHaveLength(2);
    expect(envois[1]!.corps).toMatchObject({ version: 1, domain: "ecole-du-lac.cd" });
    await user.click(screen.getByRole("button", { name: "Créer un autre établissement" }));
    expect(routeur.push).toHaveBeenLastCalledWith("/plateforme/etablissements/nouveau");
  });

  it("montre sur son champ un domaine déjà pris, et ne crée rien", async () => {
    const user = userEvent.setup();
    simulerApi({
      [FICHE]: { corps: DEMANDE },
      "POST /platform/applications/d-1/accept": {
        statut: 409,
        corps: {
          code: "DOMAIN_ALREADY_USED",
          message: "Ce domaine est déjà utilisé par un autre établissement.",
          details: [],
        },
      },
    });
    ouvrirFiche();
    await user.click(await screen.findByRole("button", { name: "Accepter" }));
    const panneau = await screen.findByRole("dialog", { name: "Accepter la demande" });
    await user.type(within(panneau).getByLabelText("Domaine"), "pris.cd{Enter}");
    expect(
      await within(panneau).findByText(/Ce domaine est déjà utilisé/),
    ).toBeInTheDocument();
    expect(within(panneau).getByLabelText("Domaine")).toHaveValue("pris.cd");
    expect(screen.queryByText("École du Lac est créé.")).toBeNull();
  });

  it.each([
    ["Mettre en attente", "hold", "on_hold", "Mettre en attente"],
    ["Refuser", "refuse", "refused", "Refuser la demande"],
  ] as const)("%s demande un motif, puis dit si l'e-mail n'est pas parti", async (
    geste,
    chemin,
    statut,
    bouton,
  ) => {
    const user = userEvent.setup();
    const suite = {
      ...DEMANDE,
      ...DECIDEE,
      status: statut,
      decision_reason: "Agrément manquant",
    };
    let tranchee = false;
    const appels = apiQuiConfirme(
      chemin,
      () => {
        tranchee = true;
        return { corps: { application: suite, email_sent: false } };
      },
      { [FICHE]: () => ({ corps: tranchee ? suite : DEMANDE }) },
    );
    ouvrirFiche();
    await user.click(await screen.findByRole("button", { name: "Autres décisions" }));
    await user.click(await screen.findByRole("menuitem", { name: geste }));
    const panneau = await screen.findByRole("dialog", { name: bouton });
    const valider = within(panneau).getByRole("button", { name: bouton });
    await user.click(valider);
    expect(within(panneau).getByLabelText("Motif")).toHaveAccessibleDescription(
      /Indiquez le motif, en 5 caractères au moins\./,
    );
    await user.type(within(panneau).getByLabelText("Motif"), "Agrément manquant");
    await user.click(valider);
    await confirmer(user);

    expect(
      await screen.findByText("L'e-mail n'a pas pu partir à aline@ecole.example."),
    ).toBeInTheDocument();
    expect(await screen.findByText("Agrément manquant")).toBeInTheDocument();
    expect(screen.getByText(/Prévenez Aline Mapendo au 0812 345 678/)).toBeInTheDocument();
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.chemin.endsWith(`/${chemin}`));
    expect(envois.at(-1)!.corps).toEqual({ reason: "Agrément manquant", version: 1 });
    // En attente, elle peut encore être acceptée ou refusée ; refusée, plus rien.
    expect(screen.queryByRole("button", { name: "Accepter" }) !== null).toBe(
      statut === "on_hold",
    );
  });

  it("relit la fiche quand quelqu'un d'autre a décidé entre-temps", async () => {
    const user = userEvent.setup();
    let ailleurs = false;
    simulerApi({
      [FICHE]: () => ({
        corps: ailleurs
          ? { ...DEMANDE, ...DECIDEE, status: "refused", decision_reason: "Hors du pays" }
          : DEMANDE,
      }),
      "POST /platform/applications/d-1/refuse": () => {
        ailleurs = true;
        return {
          statut: 409,
          corps: {
            code: "APPLICATION_ALREADY_DECIDED",
            message:
              "Cette demande est déjà acceptée ou refusée : sa décision ne change plus.",
            details: [],
          },
        };
      },
    });
    ouvrirFiche();
    await user.click(await screen.findByRole("button", { name: "Autres décisions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Refuser" }));
    const panneau = await screen.findByRole("dialog", { name: "Refuser la demande" });
    await user.type(within(panneau).getByLabelText("Motif"), "Trop loin de tout");
    await act(async () => {
      await user.click(within(panneau).getByRole("button", { name: "Refuser la demande" }));
    });
    expect(await within(panneau).findByText(/déjà acceptée ou refusée/)).toBeInTheDocument();
    await user.click(within(panneau).getByRole("button", { name: "Annuler" }));
    expect(await screen.findByText("Hors du pays")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Accepter" })).toBeNull();
  });
});
