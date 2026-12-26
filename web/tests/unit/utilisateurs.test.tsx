import * as React from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FicheUtilisateur } from "@/features/utilisateurs/fiche-utilisateur";
import { FormulaireInvitation } from "@/features/utilisateurs/formulaire-invitation";
import { ListeUtilisateurs } from "@/features/utilisateurs/liste-utilisateurs";
import { formatDate, formatTime } from "@/lib/format";
import { rendreEcran, simulerApi, type AppelRecu } from "../aide/ecran";

/**
 * Écrans du cycle de vie des utilisateurs (US-03-05, US-03-06, FR-IAM-001,
 * FR-IAM-003, FR-IAM-007, FR-IAM-009, FR-IAM-011, FR-IAM-013, FR-IAM-015,
 * UX-IAM-01/02/03/06) : liste cherchée, filtrée et paginée par le serveur
 * (US-25-01) avec invitations en attente,
 * formulaire d'invitation (validation, rôles système et personnalisés, succès
 * avec ou sans e-mail, jeton jamais affiché), fiche utilisateur (onglets,
 * rôles attribués chargés à la demande, attribution d'un rôle système ou
 * personnalisé dans une ou plusieurs cibles, changement de portée, retrait
 * confirmé avec effet immédiat, désactivation, archivage avec saisie de l'e-mail,
 * réouverture avec les rôles choisis, sessions fermées une à une ou ensemble,
 * dernier administrateur actif, session expirée, utilisateur introuvable).
 * Aucune donnée réelle ; identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const USER_ID = "0195f000-0000-7000-8000-000000000010";
const OWNER_ID = "0195f000-0000-7000-8000-000000000011";

const OWNER = {
  id: OWNER_ID,
  membership_id: "0195f000-0000-7000-8000-000000000021",
  email: "owner@example.rdc",
  status: "active",
  is_owner: true,
  last_login_at: null,
  joined_at: "2026-11-01T08:00:00Z",
  invited_by: null,
  created_at: "2026-11-01T08:00:00Z",
  updated_at: "2026-11-01T08:00:00Z",
};

const MEMBRE = {
  id: USER_ID,
  membership_id: "0195f000-0000-7000-8000-000000000020",
  email: "membre@example.rdc",
  status: "suspended",
  is_owner: false,
  last_login_at: "2026-12-19T09:30:00Z",
  joined_at: "2026-12-01T08:00:00Z",
  invited_by: OWNER_ID,
  created_at: "2026-11-20T10:00:00Z",
  updated_at: "2026-12-01T08:00:00Z",
};

const INVITATION = {
  id: "0195f000-0000-7000-8000-000000000030",
  email: "invite@example.rdc",
  role_code: "ENSEIGNANT",
  expires_at: "2026-12-24T10:00:00Z",
  created_at: "2026-12-21T10:00:00Z",
};

const SESSION_1 = {
  id: "0195f000-0000-7000-8000-000000000040",
  current: false,
  device: "Chrome · Windows",
  agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0",
  ip_address: "203.0.113.10",
  created_at: "2026-12-18T08:00:00Z",
  last_activity_at: "2026-12-19T09:30:00Z",
  expires_at: "2026-12-19T10:00:00Z",
};

const SESSION_2 = {
  id: "0195f000-0000-7000-8000-000000000041",
  current: true,
  device: "Safari · iOS",
  agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/604.1",
  ip_address: "198.51.100.23",
  created_at: "2026-12-17T12:00:00Z",
  last_activity_at: "2026-12-21T08:15:00Z",
  expires_at: "2026-12-24T12:00:00Z",
};

const ROLES_SYSTEME = [
  {
    code: "DIRECTEUR",
    name: "Directeur",
    description: "Direction de l'école fondamentale.",
    secondary_only: false,
    permissions: ["audit.read"],
  },
  {
    code: "SURVEILLANT",
    name: "Surveillant",
    description: "Surveillance des présences du secondaire.",
    secondary_only: true,
    permissions: ["attendance.read"],
  },
];

const ROLES_PERSONNALISES = [
  {
    id: "0195f000-0000-7000-8000-000000000050",
    code: "BIBLIO_AIDE",
    name: "Aide bibliothèque",
    description: "Prêt et retour des ouvrages.",
    active: true,
    scope: "tenant",
    scopes: [],
    permissions: ["library.read"],
    used: false,
    used_count: 0,
    created_at: "2026-12-20T10:00:00Z",
    updated_at: "2026-12-20T10:00:00Z",
  },
  {
    id: "0195f000-0000-7000-8000-000000000051",
    code: "ANCIEN_ROLE",
    name: "Ancien rôle",
    description: "Rôle désactivé qui ne doit pas être proposé.",
    active: false,
    scope: "tenant",
    scopes: [],
    permissions: ["student.read"],
    used: false,
    used_count: 0,
    created_at: "2026-12-19T10:00:00Z",
    updated_at: "2026-12-19T10:00:00Z",
  },
];

const ROLE_PERSONNALISE_RESTREINT = {
  id: "0195f000-0000-7000-8000-000000000052",
  code: "PROF_6E",
  name: "Professeur de 6e",
  description: "Cahier de textes et notes de la 6e.",
  active: true,
  scope: "restricted",
  scopes: [{ type: "grade", id: null }],
  permissions: ["grades.write"],
  used: false,
  used_count: 0,
  created_at: "2026-12-20T10:00:00Z",
  updated_at: "2026-12-20T10:00:00Z",
};

const CLASSE_A = {
  id: "0195f000-0000-7000-8000-000000000070",
  display_name: "6e A",
  status: "active",
  campus: null,
};
const CLASSE_B = {
  ...CLASSE_A,
  id: "0195f000-0000-7000-8000-000000000071",
  display_name: "6e B",
};

const ROLE_DIRECTEUR = {
  id: "0195f000-0000-7000-8000-000000000060",
  kind: "system",
  role_code: "DIRECTEUR",
  role_name: "Directeur",
  custom_role_id: null,
  secondary_only: false,
  active: true,
  scope: "tenant",
  scopes: [],
  permissions: ["audit.read"],
  assigned_by: OWNER_ID,
  assigned_by_name: "Kabeya Ruth",
  assigned_at: "2026-12-20T10:00:00Z",
  version: 3,
};

const ROLE_BIBLIO_RESTREINT = {
  id: "0195f000-0000-7000-8000-000000000061",
  kind: "custom",
  role_code: "BIBLIO_AIDE",
  role_name: "Aide bibliothèque",
  custom_role_id: "0195f000-0000-7000-8000-000000000050",
  secondary_only: false,
  active: true,
  scope: "restricted",
  scopes: [{ type: "grade", id: null }],
  permissions: ["library.read"],
  assigned_by: OWNER_ID,
  assigned_at: "2026-12-21T10:00:00Z",
};

const ROLE_SURVEILLANT_ATTRIBUE = {
  id: "0195f000-0000-7000-8000-000000000062",
  kind: "system",
  role_code: "SURVEILLANT",
  role_name: "Surveillant",
  custom_role_id: null,
  secondary_only: true,
  active: true,
  scope: "tenant",
  scopes: [],
  permissions: ["attendance.read"],
  assigned_by: OWNER_ID,
  assigned_at: "2026-12-20T11:00:00Z",
};

const ROLE_ANCIEN_DESACTIVE = {
  id: "0195f000-0000-7000-8000-000000000063",
  kind: "custom",
  role_code: "ANCIEN_ROLE",
  role_name: "Ancien rôle",
  custom_role_id: "0195f000-0000-7000-8000-000000000051",
  secondary_only: false,
  active: false,
  scope: "tenant",
  scopes: [],
  permissions: ["student.read"],
  assigned_by: OWNER_ID,
  assigned_at: "2026-12-19T11:00:00Z",
};

function reponse(status: number, corps: unknown): Response {
  return new Response(status === 204 ? null : JSON.stringify(corps), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function erreurApi(
  status: number,
  code: string,
  requestId?: string,
): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details: [],
    request_id: requestId ?? null,
    trace_id: "trace-test",
  });
}

function installerFetch(...reponses: Array<Response | Error>) {
  const fetchMock = vi.fn();
  for (const element of reponses) {
    if (element instanceof Error) {
      fetchMock.mockRejectedValueOnce(element);
    } else {
      fetchMock.mockResolvedValueOnce(element);
    }
  }
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function installerFetchRoutes(
  routeur: (url: string, init?: RequestInit) => Response | undefined,
) {
  const fetchMock = vi.fn((url: string, init?: RequestInit) =>
    Promise.resolve(
      routeur(String(url), init) ??
        reponse(500, { code: "INTERNAL_ERROR", message: "URL inattendue" }),
    ),
  );
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
});

/* -------------------------------------------------------------------------- */
/* Liste des utilisateurs (UX-IAM-01)                                         */
/* -------------------------------------------------------------------------- */

const rendreListe = (
  permissions = ["user.read", "user.create"],
  url = "/administration/utilisateurs",
) => rendreEcran(<ListeUtilisateurs />, { url, session: { permissions } });

const page = (items: unknown[], total = items.length) => ({
  corps: { items, page: 1, page_size: 25, total },
});

/** Une page telle que la découpe le serveur, d'après la requête reçue. */
function decouper(elements: readonly unknown[], { recherche }: AppelRecu) {
  const numero = Number(recherche.get("page") ?? 1);
  const taille = Math.min(100, Number(recherche.get("page_size") ?? 100));
  return page(
    elements.slice((numero - 1) * taille, numero * taille),
    elements.length,
  );
}

const CENT_UN_MEMBRES = Array.from({ length: 101 }, (_, rang) => ({
  ...MEMBRE,
  id: `0195f000-0000-7000-8000-000000001${String(rang).padStart(3, "0")}`,
  email: `membre${rang + 1}@example.rdc`,
}));

describe("ListeUtilisateurs", () => {
  it("ne propose d'inviter qu'à qui peut le faire", async () => {
    simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": page([]),
    });
    rendreListe(["user.read"]);
    expect((await screen.findAllByText(OWNER.email)).length).toBeGreaterThan(0);
    expect(
      screen.queryByRole("button", { name: "Inviter un utilisateur" }),
    ).not.toBeInTheDocument();
  });

  it("affiche membres, statuts et invitations en attente, puis navigue", async () => {
    simulerApi({
      "GET /api/users": page([
        OWNER,
        { ...MEMBRE, display_name: "Mukendi Jean" },
      ]),
      "GET /api/invitations": page([
        { ...INVITATION, token: "jeton-qui-ne-doit-pas-etre-affiche" },
      ]),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();

    expect(
      (await screen.findAllByText(OWNER.email)).length,
    ).toBeGreaterThan(0);
    // Le nom de la personne rattachée d'abord, son adresse ensuite.
    expect(screen.getAllByText("Mukendi Jean").length).toBeGreaterThan(0);
    expect(screen.getAllByText(MEMBRE.email).length).toBeGreaterThan(0);
    expect(screen.getByText("2 membres")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Ouvrez la fiche d'un membre pour lui attribuer ou retirer un rôle dans une portée donnée, avec effet immédiat.",
      ),
    ).toBeInTheDocument();

    // Statuts et rôle propriétaire.
    expect(screen.getAllByText("Actif").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Propriétaire").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Désactivé").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Jamais").length).toBeGreaterThan(0);

    // Invitations en attente, sans jeton affiché.
    expect(
      await screen.findByRole("heading", { name: "Invitations en attente (1)" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText(INVITATION.email).length).toBeGreaterThan(0);
    expect(screen.getAllByText("ENSEIGNANT").length).toBeGreaterThan(0);
    expect(screen.queryByText(/jeton-qui-ne-doit-pas/)).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Inviter un utilisateur" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith(
      "/administration/utilisateurs/inviter",
    );

    // Toute la ligne mène à la fiche : le lien porte l'adresse du membre.
    const fiches = screen.getAllByRole("link", { name: OWNER.email });
    expect(fiches.length).toBeGreaterThan(0);
    for (const fiche of fiches) {
      expect(fiche).toHaveAttribute(
        "href",
        `/administration/utilisateurs/${OWNER_ID}`,
      );
    }
  });

  it("atteint le cent unième membre et la cent unième invitation page par page", async () => {
    simulerApi({
      "GET /api/users": (appel) => decouper(CENT_UN_MEMBRES, appel),
      "GET /api/invitations": (appel) =>
        decouper(
          CENT_UN_MEMBRES.map(({ id, email }) => ({
            ...INVITATION,
            id,
            email: `invite-${email}`,
          })),
          appel,
        ),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();

    expect(await screen.findByText("101 membres")).toBeInTheDocument();
    const pagesMembres = screen.getByRole("navigation", { name: "Pagination" });
    expect(pagesMembres).toHaveTextContent("Page 1 sur 5");
    expect(screen.queryByText("membre101@example.rdc")).not.toBeInTheDocument();
    for (let suivante = 2; suivante <= 5; suivante += 1) {
      await user.click(
        within(pagesMembres).getByRole("button", { name: "Suivant" }),
      );
      await waitFor(() =>
        expect(pagesMembres).toHaveTextContent(`Page ${suivante} sur 5`),
      );
    }
    expect(
      (await screen.findAllByText("membre101@example.rdc")).length,
    ).toBeGreaterThan(0);

    expect(
      screen.getByRole("heading", { name: "Invitations en attente (101)" }),
    ).toBeInTheDocument();
    const pagesInvitations = screen.getByRole("navigation", {
      name: "Pagination des invitations",
    });
    for (let suivante = 2; suivante <= 6; suivante += 1) {
      await user.click(
        within(pagesInvitations).getByRole("button", { name: "Suivant" }),
      );
      await waitFor(() =>
        expect(pagesInvitations).toHaveTextContent(`Page ${suivante} sur 6`),
      );
    }
    expect(
      await screen.findByText("invite-membre101@example.rdc"),
    ).toBeInTheDocument();
  });

  it("laisse revenir d'une page d'invitations qui n'existe plus", async () => {
    let attente = CENT_UN_MEMBRES.slice(0, 21).map(({ id, email }) => ({
      ...INVITATION,
      id,
      email: `invite-${email}`,
    }));
    simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": (appel) => decouper(attente, appel),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();
    const pages = await screen.findByRole("navigation", {
      name: "Pagination des invitations",
    });
    // Une invitation est acceptée pendant qu'on lit la première page.
    attente = attente.slice(0, 20);
    await user.click(within(pages).getByRole("button", { name: "Suivant" }));
    expect(
      await screen.findByRole("heading", {
        name: "Invitations en attente (20)",
      }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Précédent" }));
    expect(
      await screen.findByText("invite-membre1@example.rdc"),
    ).toBeInTheDocument();
  });

  it("revient à la dernière page de membres quand celle de l'adresse n'existe plus", async () => {
    // Le seul membre actif de la deuxième page vient d'être désactivé.
    simulerApi({
      "GET /api/users": (appel) =>
        decouper(CENT_UN_MEMBRES.slice(0, 25), appel),
      "GET /api/invitations": page([]),
    });
    rendreListe(
      undefined,
      "/administration/utilisateurs?status=active&page=2",
    );
    expect(
      (await screen.findAllByText("membre25@example.rdc")).length,
    ).toBeGreaterThan(0);
    expect(window.location.search).toBe("?status=active");
  });

  it("cherche, filtre et trie sur le serveur, pas dans la page affichée", async () => {
    const appels = simulerApi({
      "GET /api/users": ({ recherche }) =>
        page(recherche.get("status") === "suspended" ? [MEMBRE] : [OWNER, MEMBRE]),
      "GET /api/invitations": page([]),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();
    const derniere = () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/api/users")
        .at(-1)!.recherche;

    const tableau = await screen.findByRole("table", {
      name: "Utilisateurs de l'établissement",
    });
    expect(
      await screen.findByText("Aucune invitation en attente"),
    ).toBeInTheDocument();
    for (const [titre, tri] of [
      ["Utilisateur", "name"],
      ["Utilisateur", "-name"],
      ["Dernière connexion", "last_login_at"],
    ] as const) {
      await user.click(within(tableau).getByRole("button", { name: titre }));
      await waitFor(() => expect(derniere().get("sort")).toBe(tri));
    }

    await user.click(
      screen.getByRole("combobox", { name: "Filtrer par statut" }),
    );
    await user.click(await screen.findByRole("option", { name: "Désactivé" }));
    await waitFor(() => {
      expect(screen.queryAllByText(OWNER.email)).toHaveLength(0);
    });
    expect(screen.getAllByText(MEMBRE.email).length).toBeGreaterThan(0);
    expect(derniere().get("status")).toBe("suspended");

    await user.type(
      screen.getByRole("searchbox", { name: "Rechercher par nom ou e-mail…" }),
      "mukendi",
    );
    await waitFor(() => expect(derniere().get("q")).toBe("mukendi"));
    expect(derniere().get("page")).toBe("1");
  });

  it("montre les rôles réels et filtre par rôle de l'école", async () => {
    const roles = [
      {
        kind: "system",
        code: "SURVEILLANT",
        name: "Surveillant",
        active: true,
        restricted: true,
      },
    ];
    const appels = simulerApi({
      "GET /api/users": page([
        { ...OWNER, roles: [] },
        { ...MEMBRE, roles },
        { ...MEMBRE, id: SESSION_1.id, email: "sans@example.rdc", roles: [] },
      ]),
      "GET /api/invitations": page([]),
      "GET /api/roles": { corps: { roles: ROLES_SYSTEME } },
      "GET /api/roles/custom": { corps: { roles: ROLES_PERSONNALISES } },
    });
    const user = userEvent.setup({ delay: null });
    rendreListe(["user.read", "role.read"]);
    const tableau = await screen.findByRole("table", {
      name: "Utilisateurs de l'établissement",
    });
    expect(tableau).toHaveTextContent("Surveillant (portée limitée)");
    expect(tableau).toHaveTextContent("Aucun rôle");
    expect(tableau).toHaveTextContent("Propriétaire");
    expect(screen.queryByText("Membre")).not.toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Filtrer par rôle" }));
    for (const name of [
      "Propriétaire",
      "Directeur",
      "Aide bibliothèque",
      "Sans rôle",
    ]) {
      expect(await screen.findByRole("option", { name })).toBeInTheDocument();
    }
    await user.click(screen.getByRole("option", { name: "Aide bibliothèque" }));
    await waitFor(() =>
      expect(
        appels.mock.calls
          .map(([appel]) => appel)
          .filter(({ chemin }) => chemin === "/api/users")
          .at(-1)!
          .recherche.get("role"),
      ).toBe("BIBLIO_AIDE"),
    );
  });

  /** Une invitation qu'on peut gérer, avec son nom et sa portée. */
  const GERABLE = {
    ...INVITATION,
    person_name: "Ilunga Paul",
    role_name: "Surveillant",
    roles: [
      {
        role_code: "SURVEILLANT",
        role_name: "Surveillant",
        scopes: [{ type: "class", id: null }],
      },
    ],
    expired: true,
    manageable: true,
  };

  it("renvoie une invitation expirée à l'adresse corrigée", async () => {
    let invitations: unknown[] = [GERABLE];
    let recu: unknown = null;
    simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": () => page(invitations),
      [`POST /api/invitations/${INVITATION.id}/resend`]: (appel) => {
        recu = appel.corps;
        invitations = [
          { ...GERABLE, email: "ilunga@example.rdc", expired: false },
        ];
        return {
          statut: 201,
          corps: {
            invitation: {
              ...INVITATION,
              email: "ilunga@example.rdc",
              status: "pending",
            },
            invitation_email_sent: true,
          },
        };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();
    // Le nom et la portée se lisent ; expirée se dit.
    const section = await screen.findByRole("region", {
      name: /Invitations en attente/,
    });
    expect(await within(section).findByText("Ilunga Paul")).toBeInTheDocument();
    expect(section).toHaveTextContent("Surveillant (Toutes les classes)");
    expect(section).toHaveTextContent(/expirée/);

    await user.click(
      within(section).getByRole("button", {
        name: "Actions pour Ilunga Paul",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Renvoyer ou corriger l'adresse",
      }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Renvoyer l'invitation",
    });
    const champ = within(dialogue).getByLabelText(/Adresse e-mail/);
    expect(champ).toHaveValue(INVITATION.email);
    await user.clear(champ);
    await user.type(champ, "ilunga@example.rdc");
    await user.click(within(dialogue).getByRole("button", { name: "Renvoyer" }));
    expect(
      await screen.findByText("Invitation renvoyée à ilunga@example.rdc."),
    ).toBeInTheDocument();
    expect(recu).toEqual({ email: "ilunga@example.rdc" });
    expect(await within(section).findByText("ilunga@example.rdc")).toBeInTheDocument();
    expect(section).not.toHaveTextContent(/expirée/);
  });

  it("annule une invitation partie à une mauvaise adresse", async () => {
    let invitations: unknown[] = [GERABLE];
    const appels = simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": () => page(invitations),
      [`DELETE /api/invitations/${INVITATION.id}`]: () => {
        invitations = [];
        return { statut: 204 };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();
    await user.click(
      await screen.findByRole("button", { name: "Actions pour Ilunga Paul" }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Annuler l'invitation" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent(
      `Le lien envoyé à ${INVITATION.email} n'ouvrira plus rien.`,
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Annuler l'invitation" }),
    );
    expect(
      await screen.findByText(`Invitation de ${INVITATION.email} annulée.`),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Aucune invitation en attente"),
    ).toBeInTheDocument();
    expect(
      appels.mock.calls.filter(([appel]) => appel.methode === "DELETE"),
    ).toHaveLength(1);
  });

  it("ne propose rien sur une invitation à qui ne peut pas inviter", async () => {
    simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": page([GERABLE]),
    });
    rendreListe(["user.read"]);
    expect(await screen.findByText("Ilunga Paul")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /^Actions pour/ }),
    ).not.toBeInTheDocument();
  });

  it("cherche une invitation par nom ou par adresse sur le serveur", async () => {
    const appels = simulerApi({
      "GET /api/users": page([OWNER]),
      "GET /api/invitations": ({ recherche }) =>
        recherche.get("q") ? page([]) : page([GERABLE], 12),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();
    await user.type(
      await screen.findByRole("searchbox", {
        name: "Rechercher une invitation",
      }),
      "mbuyi",
    );
    expect(
      await screen.findByText("Aucune invitation ne correspond à « mbuyi »."),
    ).toBeInTheDocument();
    expect(
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/api/invitations")
        .at(-1)!
        .recherche.get("q"),
    ).toBe("mbuyi");
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetchRoutes(() => erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup({ delay: null });
    rendreListe();

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("explique un refus de permission et propose de réessayer après une panne", async () => {
    installerFetchRoutes(() => erreurApi(403, "FORBIDDEN"));
    const premier = rendreListe();

    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.",
      ),
    ).toBeInTheDocument();
    premier.unmount();

    let enPanne = true;
    simulerApi({
      "GET /api/users": () =>
        enPanne
          ? erreurApi(503, "SERVICE_UNAVAILABLE", "req_users_1")
          : page([OWNER]),
      "GET /api/invitations": page([]),
    });
    const user = userEvent.setup({ delay: null });
    rendreListe();

    expect(await screen.findByText("req_users_1")).toBeInTheDocument();
    enPanne = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      (await screen.findAllByText(OWNER.email)).length,
    ).toBeGreaterThan(0);
  });
});

/* -------------------------------------------------------------------------- */
/* Formulaire d'invitation (UX-IAM-02)                                        */
/* -------------------------------------------------------------------------- */

function reponsesRoles() {
  return [
    reponse(200, { roles: ROLES_SYSTEME }),
    reponse(200, { roles: ROLES_PERSONNALISES }),
  ];
}

describe("FormulaireInvitation", () => {
  it("valide la saisie, transmet la requête et n'affiche jamais le jeton", async () => {
    const fetchMock = installerFetch(
      ...reponsesRoles(),
      reponse(201, {
        invitation: { ...INVITATION, status: "pending" },
        invitation_token: "jeton-brut-tres-secret",
        invitation_email_sent: true,
      }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    const champEmail = await screen.findByLabelText(/Adresse e-mail/);
    await user.click(champEmail);
    await user.paste("  invite@example.rdc  ");

    // Les rôles système et le rôle personnalisé actif sont proposés ; le
    // rôle personnalisé désactivé est exclu.
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    expect(await screen.findByRole("option", { name: "Directeur" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Surveillant" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Aide bibliothèque" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Ancien rôle/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: "Directeur" }));

    // Aperçu avant envoi.
    expect(
      screen.getByRole("heading", { name: "Aperçu de l'invitation" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Directeur").length).toBeGreaterThan(0);
    expect(screen.getAllByText("72 heures (3 jours)").length).toBeGreaterThan(0);

    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );

    expect(
      await screen.findByText("Invitation enregistrée"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Un e-mail contenant le lien d'activation a été envoyé à/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/jeton-brut-tres-secret/)).not.toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(3);
    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(url).toBe("/api/invitations");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "invite@example.rdc",
      roles: [{ role_code: "DIRECTEUR", scopes: [] }],
      expires_in_hours: 72,
    });

    // Réinitialisation pour inviter une autre personne.
    await user.click(
      screen.getByRole("button", { name: "Inviter un autre utilisateur" }),
    );
    expect(await screen.findByLabelText(/Adresse e-mail/)).toHaveValue("");

    await user.click(
      screen.getByRole("button", { name: "Retour à la liste des utilisateurs" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/administration/utilisateurs");
  });

  it("fait confirmer l'identité pour un rôle sensible, puis envoie l'invitation", async () => {
    const fetchMock = installerFetch(
      ...reponsesRoles(),
      erreurApi(401, "STEP_UP_REQUIRED"),
      reponse(200, { verified: true, expires_in: 300 }),
      reponse(201, {
        invitation: { ...INVITATION, status: "pending" },
        invitation_email_sent: true,
      }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    await user.click(await screen.findByLabelText(/Adresse e-mail/));
    await user.paste("invite@example.rdc");
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(await screen.findByRole("option", { name: "Directeur" }));
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );
    const confirmation = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(confirmation).getByLabelText(/Mot de passe/),
      "secret-de-test",
    );
    await user.click(
      within(confirmation).getByRole("button", { name: /Confirmer/ }),
    );

    expect(
      await screen.findByText("Invitation enregistrée"),
    ).toBeInTheDocument();
    expect(fetchMock.mock.calls.slice(2).map(([url]) => url)).toEqual([
      "/api/invitations",
      "/api/auth/step-up",
      "/api/invitations",
    ]);
  });

  it("invite avec un nom, deux rôles, et deux classes pour le surveillant", async () => {
    let envoye: unknown = null;
    simulerApi({
      "GET /api/roles": {
        corps: {
          roles: ROLES_SYSTEME.map((role) =>
            role.code === "SURVEILLANT"
              ? { ...role, scope_required: true }
              : role,
          ),
        },
      },
      "GET /api/roles/custom": { corps: { roles: ROLES_PERSONNALISES } },
      "GET /academics/classes": { corps: { items: [CLASSE_A, CLASSE_B] } },
      [`GET /academics/classes/${CLASSE_A.id}`]: { corps: CLASSE_A },
      [`GET /academics/classes/${CLASSE_B.id}`]: { corps: CLASSE_B },
      "POST /api/invitations": (appel) => {
        envoye = appel.corps;
        return {
          statut: 201,
          corps: {
            invitation: { ...INVITATION, status: "pending" },
            invitation_email_sent: true,
          },
        };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />, {
      session: { permissions: ["user.create", "academic.class.read"] },
    });
    await user.type(
      await screen.findByLabelText(/Adresse e-mail/),
      "invite@example.rdc",
    );
    await user.type(screen.getByLabelText(/Nom de la personne/), "Ilunga Paul");
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(await screen.findByRole("option", { name: "Surveillant" }));

    // Ses classes se choisissent : rien n'est supposé.
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(await screen.findByText("Dites où vaut ce rôle.")).toBeInTheDocument();
    expect(envoye).toBeNull();
    await user.click(
      screen.getByRole("radio", { name: /certaines classes/ }),
    );
    for (const nom of [/6e A/, /6e B/]) {
      await user.click(
        screen.getByRole("combobox", { name: "Ajouter une classe" }),
      );
      await user.click(await screen.findByRole("option", { name: nom }));
    }

    await user.click(
      screen.getByRole("button", { name: "Ajouter un autre rôle" }),
    );
    await user.click(screen.getByRole("combobox", { name: /^Rôle 2/ }));
    await user.click(
      await screen.findByRole("option", { name: "Aide bibliothèque" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(
      await screen.findByText("Surveillant, Aide bibliothèque"),
    ).toBeInTheDocument();
    expect(envoye).toEqual({
      email: "invite@example.rdc",
      person_name: "Ilunga Paul",
      roles: [
        {
          role_code: "SURVEILLANT",
          scopes: [
            { type: "class", id: CLASSE_A.id },
            { type: "class", id: CLASSE_B.id },
          ],
        },
        { role_code: "BIBLIO_AIDE", scopes: [] },
      ],
      expires_in_hours: 72,
    });
  });

  it("signale un enregistrement sans envoi d'e-mail", async () => {
    installerFetch(
      ...reponsesRoles(),
      reponse(201, {
        invitation: { ...INVITATION, status: "pending" },
        invitation_email_sent: false,
      }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    await user.click(await screen.findByLabelText(/Adresse e-mail/));
    await user.paste("invite@example.rdc");
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(
      await screen.findByRole("option", { name: "Surveillant" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );

    const alerte = await screen.findByText(
      /mais l'e-mail n'a pas pu être envoyé/,
    );
    expect(alerte.closest("[role='alert']")).not.toBeNull();
  });

  it("bloque l'envoi sur une saisie invalide sans appeler l'API", async () => {
    const fetchMock = installerFetch(...reponsesRoles());
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    const champEmail = await screen.findByLabelText(/Adresse e-mail/);
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(
      await screen.findByText("L'adresse e-mail est obligatoire."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Choisissez un rôle pour cette invitation."),
    ).toBeInTheDocument();

    await user.click(champEmail);
    await user.paste("pas-une-adresse");
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(
      await screen.findByText("Saisissez une adresse e-mail valide."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("affiche une erreur métier traduite sans message brut serveur", async () => {
    installerFetch(
      ...reponsesRoles(),
      erreurApi(422, "VALIDATION_ERROR"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    await user.click(await screen.findByLabelText(/Adresse e-mail/));
    await user.paste("invite@example.rdc");
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(
      await screen.findByRole("option", { name: "Directeur" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Envoyer l'invitation" }),
    );

    expect(
      await screen.findByText(
        "Les informations saisies sont invalides. Vérifiez l'adresse e-mail et le rôle choisi.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("reste utilisable si le catalogue des rôles personnalisés est indisponible", async () => {
    installerFetch(
      reponse(200, { roles: ROLES_SYSTEME }),
      erreurApi(503, "SERVICE_UNAVAILABLE"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    await user.click(await screen.findByRole("combobox", { name: /^Rôle/ }));
    expect(
      await screen.findByRole("option", { name: "Directeur" }),
    ).toBeInTheDocument();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FormulaireInvitation />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });
});

/* -------------------------------------------------------------------------- */
/* Fiche utilisateur (UX-IAM-03)                                              */
/* -------------------------------------------------------------------------- */

function reponsesFiche(
  utilisateur: typeof MEMBRE | typeof OWNER = { ...MEMBRE, status: "active" },
  sessions: unknown[] = [SESSION_1],
) {
  return [
    reponse(200, { user: utilisateur }),
    reponse(200, { sessions }),
  ];
}

function reponseRolesMembre(
  roles: unknown[] = [ROLE_DIRECTEUR, ROLE_BIBLIO_RESTREINT],
  isOwner = false,
) {
  return reponse(200, {
    user_id: USER_ID,
    membership_id: MEMBRE.membership_id,
    is_owner: isOwner,
    roles,
  });
}

function reponsesCatalogue() {
  return [
    reponse(200, { roles: ROLES_SYSTEME }),
    reponse(200, {
      roles: [...ROLES_PERSONNALISES, ROLE_PERSONNALISE_RESTREINT],
    }),
  ];
}

/** Les droits de qui gère les comptes : une direction, pas un préfet des études. */
const GESTION = {
  session: {
    permissions: ["user.read", "user.disable", "user.session.revoke", "role.assign"],
  },
};

describe("FicheUtilisateur", () => {
  it("se lit sans aucun bouton d'action pour qui ne gère pas les comptes", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1]),
      reponseRolesMembre([ROLE_DIRECTEUR]),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, {
      session: { permissions: ["user.read"] },
    });
    await screen.findByRole("heading", { name: MEMBRE.email });
    const absents = [
      "Envoyer un lien de réinitialisation",
      "Désactiver le compte",
      "Archiver le compte",
      "Révoquer toutes les sessions",
    ];
    for (const name of absents) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(await screen.findByText("Rôle système")).toBeInTheDocument();
    for (const name of ["Attribuer un rôle", /^Retirer le rôle/]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
  });

  it("affiche l'identité, les sessions actives et les onglets", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1, SESSION_2]),
      reponseRolesMembre([ROLE_DIRECTEUR, ROLE_BIBLIO_RESTREINT]),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    expect(
      await screen.findByRole("heading", { name: MEMBRE.email }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Actif").length).toBeGreaterThan(0);
    expect(
      screen.getByRole("tab", { name: "Sessions", selected: true }),
    ).toBeInTheDocument();

    // Sessions affichées avec indication de session actuelle.
    expect(screen.getAllByText(SESSION_1.device).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Session actuelle").length).toBeGreaterThan(0);
    expect(screen.getAllByText("203.0.113.10").length).toBeGreaterThan(0);

    expect(fetchMock.mock.calls[0]?.[0]).toBe(`/api/users/${USER_ID}`);
    expect(fetchMock.mock.calls[1]?.[0]).toBe(
      `/api/users/${USER_ID}/sessions`,
    );

    // Onglet Rôles chargé à la demande depuis l'API.
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(await screen.findByText("Rôle système")).toBeInTheDocument();
    expect(fetchMock.mock.calls[2]?.[0]).toBe(
      `/api/users/${USER_ID}/roles`,
    );
    const panneauRoles = screen.getByRole("tabpanel");
    expect(panneauRoles.textContent).toContain("Directeur");
    expect(panneauRoles.textContent).toContain("Aide bibliothèque");
    expect(panneauRoles.textContent).toContain("Tous les grades");
    expect(panneauRoles.textContent).toContain("par Kabeya Ruth");
    expect(panneauRoles.textContent).toContain(
      "par une personne qui n'est plus là",
    );
    expect(panneauRoles.textContent).not.toContain(OWNER_ID);

    // Onglet Audit : lien vers le journal d'audit filtré sur ce membre (US-03-07).
    await user.click(screen.getByRole("tab", { name: "Audit" }));
    expect(screen.getByRole("tabpanel").textContent).toContain(
      "journal d'audit",
    );
    await user.click(
      screen.getByRole("button", { name: "Consulter le journal d'audit" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith(
      `/administration/audit?cible=${USER_ID}`,
    );

    await user.click(
      screen.getByRole("button", { name: "Retour à la liste" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/administration/utilisateurs");
  });

  it("désactive le compte avec confirmation et affiche les sessions révoquées", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1]),
      reponse(200, {
        user: { ...MEMBRE, status: "suspended" },
        sessions_revoked: 2,
      }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(
      screen.getByRole("button", { name: "Désactiver le compte" }),
    );

    const dialogue = await screen.findByRole("alertdialog");
    expect(
      within(dialogue).getByText("Désactiver ce compte"),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Désactiver le compte" }),
    );

    expect(
      await screen.findByText(
        "Compte désactivé. 2 sessions ont été révoquées immédiatement.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Désactivé").length).toBeGreaterThan(0);
    expect(
      screen.queryByRole("alertdialog"),
    ).not.toBeInTheDocument();

    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(url).toBe(`/api/users/${USER_ID}/deactivate`);
    expect(init.method).toBe("POST");
    // Rien de mort à l'écran : ce qui ne se fait plus disparaît, son contraire paraît.
    expect(
      screen.queryByRole("button", { name: "Désactiver le compte" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Rouvrir le compte" }),
    ).toBeEnabled();
  });

  it("rouvre un compte archivé avec les seuls rôles gardés, et le dit", async () => {
    const corps: unknown[] = [];
    let ouvert = false;
    simulerApi({
      [`GET /api/users/${USER_ID}`]: {
        corps: {
          user: { ...MEMBRE, status: "archived", display_name: "Mukendi Jean" },
        },
      },
      [`GET /api/users/${USER_ID}/sessions`]: { corps: { sessions: [] } },
      [`GET /api/users/${USER_ID}/roles`]: () =>
        reponseRolesMembre(
          ouvert
            ? [ROLE_DIRECTEUR]
            : [ROLE_DIRECTEUR, ROLE_BIBLIO_RESTREINT, ROLE_ANCIEN_DESACTIVE],
          !ouvert,
        ),
      "POST /api/auth/step-up": { corps: { verified: true, expires_in: 300 } },
      [`POST /api/users/${USER_ID}/reactivate`]: (appel) => {
        corps.push(appel.corps);
        if (corps.length === 1) return erreurApi(401, "STEP_UP_REQUIRED");
        ouvert = true;
        return {
          corps: {
            user: { ...MEMBRE, status: "active" },
            roles_removed: ["Aide bibliothèque", "Ancien rôle"],
          },
        };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    // Le nom en titre, l'adresse dessous.
    expect(
      await screen.findByRole("heading", { name: "Mukendi Jean", level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByText(MEMBRE.email)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Rouvrir le compte" }));

    const dialogue = await screen.findByRole("dialog", {
      name: "Rouvrir ce compte",
    });
    const avant = await within(dialogue).findByRole("list", {
      name: "Rôles d'avant",
    });
    // Tout est montré ; être propriétaire ne revient que si on le demande, et un rôle
    // désactivé ne revient pas.
    expect(
      within(avant).getByRole("checkbox", { name: /Propriétaire/ }),
    ).not.toBeChecked();
    expect(
      within(avant).getByRole("checkbox", { name: /Directeur/ }),
    ).toBeChecked();
    expect(
      within(avant).getByRole("checkbox", { name: /Ancien rôle/ }),
    ).toBeDisabled();
    await user.click(
      within(avant).getByRole("checkbox", { name: /Aide bibliothèque/ }),
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Rouvrir le compte" }),
    );
    const identite = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(identite).getByLabelText(/Mot de passe/),
      "secret-de-test",
    );
    await user.click(
      within(identite).getByRole("button", { name: "Confirmer" }),
    );

    expect(
      await screen.findByText(
        "Compte rouvert. Retiré : Aide bibliothèque, Ancien rôle.",
      ),
    ).toBeInTheDocument();
    expect(corps).toEqual([
      { assignment_ids: [ROLE_DIRECTEUR.id], owner: false },
      { assignment_ids: [ROLE_DIRECTEUR.id], owner: false },
    ]);
    expect(
      screen.getByRole("button", { name: "Désactiver le compte" }),
    ).toBeEnabled();
  });

  it("renvoie vers le personnel pour un employé suspendu, au lieu d'un refus", async () => {
    installerFetch(
      ...reponsesFiche({
        ...MEMBRE,
        employee: { id: "emp-1", status: "suspended" },
      } as typeof MEMBRE),
    );
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, {
      session: {
        permissions: [...GESTION.session.permissions, "employee.read"],
      },
    });
    expect(
      await screen.findByRole("link", {
        name: "Reprenez-la depuis sa fiche d'employé",
      }),
    ).toHaveAttribute("href", "/personnel/emp-1");
    expect(
      screen.queryByRole("button", { name: "Rouvrir le compte" }),
    ).not.toBeInTheDocument();
  });

  it.each([
    [
      "PRIVILEGE_ESCALATION",
      403,
      "Vous ne pouvez rendre que des rôles dont vous détenez tous les droits. Décochez les autres.",
    ],
    [
      "EMPLOYEE_SUSPENDED",
      409,
      "Cette personne est suspendue dans le personnel. Reprenez-la d'abord depuis sa fiche d'employé.",
    ],
  ])("explique une réouverture refusée (%s)", async (code, statut, message) => {
    installerFetch(
      ...reponsesFiche(MEMBRE, []),
      reponseRolesMembre([ROLE_DIRECTEUR]),
      erreurApi(statut, code),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await user.click(
      await screen.findByRole("button", { name: "Rouvrir le compte" }),
    );
    const dialogue = await screen.findByRole("dialog");
    await within(dialogue).findByRole("checkbox", { name: /Directeur/ });
    await user.click(
      within(dialogue).getByRole("button", { name: "Rouvrir le compte" }),
    );
    expect(await within(dialogue).findByText(message)).toBeInTheDocument();
  });

  it("ferme une seule session, et jamais la sienne d'ici", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1, SESSION_2]),
      reponse(204, null),
      reponse(200, { sessions: [SESSION_2] }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    const fermer = await screen.findAllByRole("button", {
      name: `Fermer la session ${SESSION_1.device}`,
    });
    expect(
      screen.queryByRole("button", {
        name: `Fermer la session ${SESSION_2.device}`,
      }),
    ).not.toBeInTheDocument();
    await user.click(fermer[0]!);
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent(SESSION_1.device);
    await user.click(
      within(dialogue).getByRole("button", { name: "Fermer la session" }),
    );
    expect(
      await screen.findByText(`Session fermée : ${SESSION_1.device}.`),
    ).toBeInTheDocument();
    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect([init.method, url]).toEqual([
      "DELETE",
      `/api/users/${USER_ID}/sessions/${SESSION_1.id}`,
    ]);
    await waitFor(() =>
      expect(screen.queryAllByText(SESSION_1.device)).toHaveLength(0),
    );
  });

  it("dit avant le départ d'un membre que ses invitations en attente seront annulées", async () => {
    installerFetch(
      ...reponsesFiche({
        ...MEMBRE,
        status: "active",
        pending_invitations_sent: 2,
      } as typeof MEMBRE),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    for (const action of ["Désactiver le compte", "Archiver le compte"]) {
      await user.click(await screen.findByRole("button", { name: action }));
      const dialogue = await screen.findByRole("alertdialog");
      expect(
        within(dialogue).getByText(
          "Les 2 invitations en attente envoyées par ce membre seront annulées.",
        ),
      ).toBeInTheDocument();
      await user.click(within(dialogue).getByRole("button", { name: "Annuler" }));
      await waitFor(() =>
        expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
      );
    }
  });

  it("envoie un lien de réinitialisation au membre, une fois l'identité confirmée", async () => {
    let essais = 0;
    const appels = simulerApi({
      [`GET /api/users/${USER_ID}`]: {
        corps: { user: { ...MEMBRE, status: "active" } },
      },
      [`GET /api/users/${USER_ID}/sessions`]: { corps: { sessions: [SESSION_1] } },
      "POST /api/auth/step-up": { corps: { verified: true, expires_in: 300 } },
      [`POST /api/users/${USER_ID}/password-reset`]: () => {
        essais += 1;
        return essais === 1
          ? erreurApi(401, "STEP_UP_REQUIRED")
          : { statut: 201, corps: { email_sent: true } };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await user.click(
      await screen.findByRole("button", {
        name: "Envoyer un lien de réinitialisation",
      }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent(MEMBRE.email);
    expect(dialogue).toHaveTextContent("Vous ne verrez ni le lien ni le mot de passe.");
    await user.click(
      within(dialogue).getByRole("button", { name: "Envoyer le lien" }),
    );
    const confirmation = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(confirmation).getByLabelText(/Mot de passe/),
      "secret-de-test",
    );
    await user.click(
      within(confirmation).getByRole("button", { name: "Confirmer" }),
    );
    expect(
      await screen.findByText(
        `Lien envoyé à ${MEMBRE.email}. Il est valable une heure.`,
      ),
    ).toBeInTheDocument();
    expect(essais).toBe(2);
    const identite = appels.mock.calls
      .map(([appel]) => appel)
      .find(({ chemin }) => chemin === "/api/auth/step-up");
    expect(identite?.corps).toEqual({
      password: "secret-de-test",
      action: "user.password_reset",
    });
  });

  it.each([
    [
      "PRIVILEGE_ESCALATION",
      403,
      "Ce membre a des droits que vous n'avez pas. Il peut choisir « Mot de passe oublié » sur l'écran de connexion.",
    ],
    [
      "PASSWORD_RESET_RECENT",
      409,
      "Un envoi vient déjà d'être demandé pour cette personne. Réessayez dans deux minutes.",
    ],
  ])("explique un lien refusé (%s)", async (code, statut, message) => {
    installerFetch(...reponsesFiche(), erreurApi(statut, code));
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await user.click(
      await screen.findByRole("button", {
        name: "Envoyer un lien de réinitialisation",
      }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Envoyer le lien" }),
    );
    expect(await within(dialogue).findByText(message)).toBeInTheDocument();
  });

  it.each([
    ["sa propre fiche", "active", SESSION_2],
    ["un membre désactivé", "suspended", SESSION_1],
  ])("ne propose pas ce lien sur %s", async (_cas, status, session) => {
    installerFetch(...reponsesFiche({ ...MEMBRE, status }, [session]));
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await screen.findByRole("heading", { name: MEMBRE.email });
    expect(
      screen.queryByRole("button", {
        name: "Envoyer un lien de réinitialisation",
      }),
    ).not.toBeInTheDocument();
  });

  it("garde le dialogue ouvert avec le refus du dernier administrateur actif", async () => {
    installerFetch(
      ...reponsesFiche({ ...OWNER, status: "active" }, []),
      erreurApi(409, "LAST_ACTIVE_ADMIN"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={OWNER_ID} />, GESTION);

    await screen.findByRole("heading", { name: OWNER.email });
    await user.click(
      screen.getByRole("button", { name: "Désactiver le compte" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Désactiver le compte" }),
    );

    expect(
      await within(dialogue).findByText(
        "Impossible de retirer l'accès au dernier administrateur actif de l'établissement.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("exige la saisie exacte de l'e-mail pour archiver le compte", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "suspended" }, []),
      reponse(200, {
        user: { ...MEMBRE, status: "archived" },
        sessions_revoked: 0,
      }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(
      screen.getByRole("button", { name: "Archiver le compte" }),
    );

    const dialogue = await screen.findByRole("alertdialog");
    const confirmer = within(dialogue).getByRole("button", {
      name: "Archiver le compte",
    });
    expect(confirmer).toBeDisabled();

    const champ = within(dialogue).getByRole("textbox");
    await user.type(champ, "autre@example.rdc");
    expect(confirmer).toBeDisabled();

    await user.clear(champ);
    await user.type(champ, MEMBRE.email);
    expect(confirmer).toBeEnabled();
    await user.click(confirmer);

    expect(
      await screen.findByText(
        "Compte archivé. L'historique et l'audit sont conservés.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Archivé").length).toBeGreaterThan(0);

    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(url).toBe(`/api/users/${USER_ID}/archive`);
    expect(init.method).toBe("POST");
  });

  it("révoque toutes les sessions du membre puis recharge la liste", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1, SESSION_2]),
      reponse(200, { sessions_revoked: 2 }),
      reponse(200, { sessions: [] }),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(
      screen.getByRole("button", { name: "Révoquer toutes les sessions" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Révoquer les sessions" }),
    );

    expect(
      await screen.findByText(
        "Sessions révoquées. 2 sessions ont été révoquées immédiatement.",
      ),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Aucune session active"),
    ).toBeInTheDocument();
    expect(fetchMock.mock.calls[2]?.[0]).toBe(
      `/api/users/${USER_ID}/sessions/revoke`,
    );
    expect(fetchMock.mock.calls[3]?.[0]).toBe(
      `/api/users/${USER_ID}/sessions`,
    );
  });

  it("ramène à la connexion si la session expire pendant une action", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      erreurApi(401, "SESSION_INVALID"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(
      screen.getByRole("button", { name: "Désactiver le compte" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Désactiver le compte" }),
    );

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("affiche un état introuvable pour un utilisateur inconnu ou d'un autre établissement", async () => {
    installerFetch(erreurApi(404, "USER_NOT_FOUND"));
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    expect(
      await screen.findByText("Utilisateur introuvable"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cet utilisateur est introuvable dans cet établissement.",
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Retour à la liste des utilisateurs" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/administration/utilisateurs");
  });

  it("explique un refus de permission et propose de réessayer après une panne", async () => {
    installerFetch(erreurApi(403, "FORBIDDEN"));
    const premier = rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    premier.unmount();

    installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_fiche_1"),
      ...reponsesFiche(),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    expect(await screen.findByText("req_fiche_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByRole("heading", { name: MEMBRE.email }),
    ).toBeInTheDocument();
  });
});

/* -------------------------------------------------------------------------- */
/* Rôles des membres : attribution et retrait (US-03-06, UX-IAM-06)           */
/* -------------------------------------------------------------------------- */

describe("FicheUtilisateur — rôles (US-03-06)", () => {
  it("affiche les rôles attribués et retire un rôle après confirmation", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      reponseRolesMembre([
        ROLE_DIRECTEUR,
        ROLE_BIBLIO_RESTREINT,
        ROLE_SURVEILLANT_ATTRIBUE,
        ROLE_ANCIEN_DESACTIVE,
      ]),
      reponse(204, null),
      reponseRolesMembre([
        ROLE_BIBLIO_RESTREINT,
        ROLE_SURVEILLANT_ATTRIBUE,
        ROLE_ANCIEN_DESACTIVE,
      ]),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));

    expect(
      (await screen.findAllByText("Rôle système")).length,
    ).toBeGreaterThan(0);
    expect(screen.getAllByText("Rôle personnalisé").length).toBeGreaterThan(0);
    expect(screen.getByText("Secondaire uniquement")).toBeInTheDocument();
    expect(screen.getByText("Rôle désactivé")).toBeInTheDocument();
    expect(screen.getAllByText("Tous les grades").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Établissement").length).toBeGreaterThan(0);
    expect(
      screen.getAllByText(
        (contenu) =>
          contenu.includes(formatDate(ROLE_DIRECTEUR.assigned_at)) &&
          contenu.includes(formatTime(ROLE_DIRECTEUR.assigned_at)),
      ).length,
    ).toBeGreaterThan(0);
    // Retrait : confirmation explicite, effet immédiat et audit annoncés.
    await user.click(
      screen.getByRole("button", {
        name: "Retirer le rôle Directeur",
      }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    expect(within(dialogue).getByText("Retirer ce rôle")).toBeInTheDocument();
    expect(dialogue.textContent).toContain(
      "sans attendre l'expiration du jeton",
    );
    expect(dialogue.textContent).toContain("journal d'audit");
    await user.click(
      within(dialogue).getByRole("button", { name: "Retirer le rôle" }),
    );

    expect(
      await screen.findByText(
        "Rôle « Directeur » retiré. Le retrait est effectif immédiatement.",
      ),
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(
        screen.queryByRole("heading", { name: "Directeur" }),
      ).not.toBeInTheDocument();
    });

    const [urlRetrait, initRetrait] = fetchMock.mock.calls[3] as [
      string,
      RequestInit,
    ];
    expect(urlRetrait).toBe(`/api/users/${USER_ID}/roles/${ROLE_DIRECTEUR.id}`);
    expect(initRetrait.method).toBe("DELETE");
    expect(fetchMock.mock.calls[4]?.[0]).toBe(`/api/users/${USER_ID}/roles`);
  });

  it("attribue un rôle personnalisé restreint dans la portée sélectionnée", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      reponseRolesMembre([]),
      ...reponsesCatalogue(),
      reponse(201, { assignment: ROLE_BIBLIO_RESTREINT }),
      reponseRolesMembre([ROLE_BIBLIO_RESTREINT]),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(
      await screen.findByText("Aucun rôle attribué"),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Attribuer un rôle" }),
    );
    const dialogue = await screen.findByRole("dialog");
    const selectRole = await within(dialogue).findByRole("combobox", {
      name: /^Rôle/,
    });
    await user.click(selectRole);
    await user.click(
      await screen.findByRole("option", {
        name: "Professeur de 6e",
      }),
    );
    expect(
      screen.queryByRole("option", { name: /Ancien rôle/ }),
    ).not.toBeInTheDocument();

    const caseGrade = screen.getByRole("checkbox", { name: "Tous les grades" });
    expect(caseGrade).toBeChecked();

    // Au moins une cible est exigée pour un rôle à portée restreinte.
    await user.click(caseGrade);
    expect(caseGrade).not.toBeChecked();
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );
    expect(
      await screen.findByText(
        "Choisissez au moins une classe, un niveau ou un campus.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(5);

    await user.click(caseGrade);
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    expect(
      await screen.findByText(
        "Rôle « Aide bibliothèque » attribué. L'attribution prend effet immédiatement.",
      ),
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

    expect(fetchMock).toHaveBeenCalledTimes(7);
    const [urlPost, initPost] = fetchMock.mock.calls[5] as [
      string,
      RequestInit,
    ];
    expect(urlPost).toBe(`/api/users/${USER_ID}/roles`);
    expect(initPost.method).toBe("POST");
    expect(JSON.parse(String(initPost.body))).toEqual({
      custom_role_id: ROLE_PERSONNALISE_RESTREINT.id,
      scopes: [{ type: "grade", id: null }],
    });
    expect(fetchMock.mock.calls[6]?.[0]).toBe(`/api/users/${USER_ID}/roles`);
    expect(
      screen.getByRole("heading", { name: "Aide bibliothèque" }),
    ).toBeInTheDocument();
  });

  /** Fiche d'un membre actif sans rôle ; `attribution` répond au `POST`. */
  function routesFiche(
    attribution: (init: RequestInit) => Response,
    rolesSysteme: unknown[] = ROLES_SYSTEME,
    structure?: unknown,
  ) {
    return installerFetchRoutes((url, init) => {
      if (url === `/api/users/${USER_ID}`) {
        return reponse(200, { user: { ...MEMBRE, status: "active" } });
      }
      if (url === `/api/users/${USER_ID}/sessions`) {
        return reponse(200, { sessions: [] });
      }
      if (url === `/api/users/${USER_ID}/roles`) {
        return init?.method === "POST"
          ? attribution(init)
          : reponseRolesMembre([]);
      }
      if (url === "/api/roles") return reponse(200, { roles: rolesSysteme });
      if (url === "/api/roles/custom") return reponse(200, { roles: [] });
      if (url === "/api/auth/step-up") {
        return reponse(200, { verified: true, expires_in: 300 });
      }
      if (url.startsWith("/api/v1/academics/classes?")) {
        return reponse(200, { items: [CLASSE_A, CLASSE_B] });
      }
      for (const classe of [CLASSE_A, CLASSE_B]) {
        if (url === `/api/v1/academics/classes/${classe.id}`) {
          return reponse(200, classe);
        }
      }
      if (structure && url === "/api/v1/academics/structure") {
        return reponse(200, structure);
      }
      return undefined;
    });
  }

  async function ouvrirAttribution(
    user: ReturnType<typeof userEvent.setup>,
    permissions: string[] = [],
  ) {
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, {
      session: { permissions: [...GESTION.session.permissions, ...permissions] },
    });
    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    await screen.findByText("Aucun rôle attribué");
    await user.click(screen.getByRole("button", { name: "Attribuer un rôle" }));
    const dialogue = await screen.findByRole("dialog");
    await user.click(
      await within(dialogue).findByRole("combobox", { name: /^Rôle/ }),
    );
    await user.click(await screen.findByRole("option", { name: "Directeur" }));
    return dialogue;
  }

  it.each([true, false])(
    "annonce, avant de l'attribuer, qu'un rôle impose le second facteur (%s)",
    async (impose) => {
      routesFiche(
        () => reponse(500, {}),
        ROLES_SYSTEME.map((role) => ({ ...role, mfa_required: impose })),
      );
      const dialogue = await ouvrirAttribution(userEvent.setup({ delay: null }));
      const avis = within(dialogue).queryByText(/active un second facteur/);
      if (impose) expect(avis).toBeInTheDocument();
      else expect(avis).not.toBeInTheDocument();
    },
  );

  it("limite un rôle à deux classes choisies par leur nom, et en retire une", async () => {
    let envoye: unknown = null;
    routesFiche((init) => {
      envoye = JSON.parse(String(init.body));
      return reponse(201, {
        assignment: {
          ...ROLE_DIRECTEUR,
          scope: "restricted",
          scopes: [{ type: "class", id: CLASSE_B.id }],
        },
      });
    });
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user, ["academic.class.read"]);
    const attribuer = within(dialogue).getByRole("button", {
      name: "Attribuer le rôle",
    });
    await user.click(
      within(dialogue).getByRole("radio", { name: /certaines classes/ }),
    );
    // Aucune cible n'est pas « toute l'école ».
    await user.click(attribuer);
    expect(
      await within(dialogue).findByText(
        "Choisissez au moins une classe, un niveau ou un campus.",
      ),
    ).toBeInTheDocument();

    const champ = within(dialogue).getByRole("combobox", {
      name: "Ajouter une classe",
    });
    for (const nom of [/6e A/, /6e B/]) {
      await user.click(champ);
      await user.click(await screen.findByRole("option", { name: nom }));
    }
    const choisies = within(dialogue).getByRole("list", {
      name: "Cibles choisies",
    });
    await waitFor(() =>
      expect(choisies).toHaveTextContent("Classe 6e AClasse 6e B"),
    );
    // Une classe déjà choisie ne se propose plus.
    await user.click(champ);
    expect(await screen.findByText("Aucun résultat.")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await user.click(
      within(choisies).getByRole("button", { name: "Retirer Classe 6e A" }),
    );
    expect(dialogue.textContent).toContain("Directeur : Classe 6e B");
    expect(dialogue.textContent).not.toContain(CLASSE_B.id);

    await user.click(attribuer);
    expect(
      await screen.findByText(
        "Rôle « Directeur » attribué. L'attribution prend effet immédiatement.",
      ),
    ).toBeInTheDocument();
    expect(envoye).toEqual({
      role_code: "DIRECTEUR",
      scopes: [{ type: "class", id: CLASSE_B.id }],
    });
  });

  it("propose les niveaux fondamentaux au directeur d'une école qui a un secondaire", async () => {
    let envoye: unknown = null;
    const niveau = (id: string, code: string, name: string) => ({
      id: `0195f000-0000-7000-8000-0000000000${id}`,
      code,
      name,
      cycles: [],
    });
    const niveaux = [
      niveau("81", "maternelle", "Maternelle"),
      niveau("82", "primaire", "Primaire"),
      niveau("83", "secondaire", "Secondaire"),
    ];
    const proposer = ROLES_SYSTEME.map((role) =>
      role.code === "DIRECTEUR"
        ? {
            ...role,
            permissions: ["student.read", "user.read"],
            suggested_levels: ["maternelle", "primaire"],
          }
        : role,
    );
    routesFiche(
      (init) => {
        envoye = JSON.parse(String(init.body));
        return reponse(201, { assignment: ROLE_DIRECTEUR });
      },
      proposer,
      { levels: niveaux, sections: [] },
    );
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user, ["academic.class.read"]);
    await waitFor(() =>
      expect(dialogue.textContent).toContain(
        "Directeur : Niveau Maternelle, niveau Primaire",
      ),
    );
    // Ce que la limite coûte se lit avant de l'accepter.
    expect(dialogue).toHaveTextContent(
      "Ainsi limité, ce rôle n'ouvre ni les comptes, ni le personnel, ni les réglages",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );
    await waitFor(() =>
      expect(envoye).toEqual({
        role_code: "DIRECTEUR",
        scopes: niveaux
          .slice(0, 2)
          .map(({ id }) => ({ type: "education_level", id })),
      }),
    );
  });

  it("demande où vaut un surveillant, et envoie « toute l'école » quand on la choisit", async () => {
    const envoyes: unknown[] = [];
    routesFiche(
      (init) => {
        envoyes.push(JSON.parse(String(init.body)));
        return reponse(201, { assignment: ROLE_SURVEILLANT_ATTRIBUE });
      },
      ROLES_SYSTEME.map((role) => ({
        ...role,
        scope_required: role.code === "SURVEILLANT",
      })),
    );
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user);
    await user.click(
      within(dialogue).getByRole("combobox", { name: /^Rôle/ }),
    );
    await user.click(await screen.findByRole("option", { name: "Surveillant" }));
    for (const choix of within(dialogue).getAllByRole("radio")) {
      expect(choix).not.toBeChecked();
    }
    const attribuer = within(dialogue).getByRole("button", {
      name: "Attribuer le rôle",
    });
    await user.click(attribuer);
    expect(
      await within(dialogue).findByText("Dites où vaut ce rôle."),
    ).toBeInTheDocument();
    expect(envoyes).toEqual([]);
    await user.click(
      within(dialogue).getByRole("radio", { name: "Dans toute l'école" }),
    );
    await user.click(attribuer);
    await waitFor(() =>
      expect(envoyes).toEqual([
        { role_code: "SURVEILLANT", scopes: [{ type: "school", id: null }] },
      ]),
    );
  });

  it("dit pourquoi un rôle ne se donne pas dans cette école, sans le laisser choisir", async () => {
    const raison = "Ce rôle n'existe que dans une école privée.";
    routesFiche(
      () => reponse(500, {}),
      [
        ...ROLES_SYSTEME,
        {
          ...ROLES_SYSTEME[0]!,
          code: "PROMOTEUR",
          name: "Promoteur",
          not_applicable: raison,
        },
      ],
    );
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user);
    await user.click(
      within(dialogue).getByRole("combobox", { name: /^Rôle/ }),
    );
    const promoteur = await screen.findByRole("option", { name: /Promoteur/ });
    expect(promoteur).toHaveTextContent(raison);
    expect(promoteur).toHaveAttribute("aria-disabled", "true");
  });

  it("change la portée d'un rôle sans le retirer, avec la version lue", async () => {
    const recus: unknown[] = [];
    const limite = {
      ...ROLE_DIRECTEUR,
      scope: "restricted",
      scopes: [{ type: "class", id: CLASSE_A.id }],
    };
    let actuel: typeof limite = limite;
    simulerApi({
      [`GET /api/users/${USER_ID}`]: {
        corps: { user: { ...MEMBRE, status: "active" } },
      },
      [`GET /api/users/${USER_ID}/sessions`]: { corps: { sessions: [] } },
      [`GET /api/users/${USER_ID}/roles`]: () => reponseRolesMembre([actuel]),
      "GET /api/roles": { corps: { roles: ROLES_SYSTEME } },
      "GET /api/roles/custom": { corps: { roles: [] } },
      "GET /academics/classes": { corps: { items: [CLASSE_A, CLASSE_B] } },
      [`GET /academics/classes/${CLASSE_A.id}`]: { corps: CLASSE_A },
      [`GET /academics/classes/${CLASSE_B.id}`]: { corps: CLASSE_B },
      [`PUT /api/users/${USER_ID}/roles/${ROLE_DIRECTEUR.id}`]: (appel) => {
        recus.push(appel.corps);
        if (recus.length === 1) return erreurApi(409, "VERSION_CONFLICT");
        actuel = {
          ...limite,
          version: 4,
          scopes: (appel.corps as typeof limite).scopes,
        };
        return { corps: { assignment: actuel } };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, {
      session: {
        permissions: [...GESTION.session.permissions, "academic.class.read"],
      },
    });
    await user.click(await screen.findByRole("tab", { name: "Rôles" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Changer la portée du rôle Directeur",
      }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Changer la portée",
    });
    // Le rôle ne se rechoisit pas, et sa portée actuelle est déjà là.
    expect(
      await within(dialogue).findByRole("button", {
        name: "Retirer Classe 6e A",
      }),
    ).toBeInTheDocument();
    expect(
      within(dialogue).queryByRole("combobox", { name: /^Rôle/ }),
    ).not.toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("combobox", { name: "Ajouter une classe" }),
    );
    await user.click(await screen.findByRole("option", { name: /6e B/ }));
    const enregistrer = within(dialogue).getByRole("button", {
      name: "Enregistrer la portée",
    });
    await user.click(enregistrer);
    expect(
      await within(dialogue).findByText(/Quelqu'un vient de changer ce rôle/),
    ).toBeInTheDocument();
    await user.click(enregistrer);
    expect(
      await screen.findByText(
        "Portée du rôle « Directeur » changée. Elle vaut dès maintenant.",
      ),
    ).toBeInTheDocument();
    const scopes = [
      { type: "class", id: CLASSE_A.id },
      { type: "class", id: CLASSE_B.id },
    ];
    expect(recus).toEqual([
      { scopes, version: 3 },
      { scopes, version: 3 },
    ]);
    await waitFor(() =>
      expect(screen.getByRole("tabpanel")).toHaveTextContent(
        "Classe 6e A, classe 6e B",
      ),
    );
  });

  it("fait confirmer l'identité pour un rôle sensible, puis attribue sans rien ressaisir", async () => {
    let essais = 0;
    const fetchMock = routesFiche(() => {
      essais += 1;
      return essais === 1
        ? erreurApi(401, "STEP_UP_REQUIRED")
        : reponse(201, { assignment: ROLE_DIRECTEUR });
    });
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user);
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    const confirmation = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(confirmation).getByLabelText(/Mot de passe/),
      "secret-de-test",
    );
    await user.click(
      within(confirmation).getByRole("button", { name: /Confirmer/ }),
    );
    expect(
      await screen.findByText(
        "Rôle « Directeur » attribué. L'attribution prend effet immédiatement.",
      ),
    ).toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();

    const corps = fetchMock.mock.calls
      .filter(([, init]) => init?.method === "POST")
      .map(([url, init]) => [url, JSON.parse(String(init?.body))]);
    expect(corps).toEqual([
      [`/api/users/${USER_ID}/roles`, { role_code: "DIRECTEUR", scopes: [] }],
      [
        "/api/auth/step-up",
        { password: "secret-de-test", action: "role.assign" },
      ],
      [`/api/users/${USER_ID}/roles`, { role_code: "DIRECTEUR", scopes: [] }],
    ]);
  });

  it("n'attribue rien si l'identité n'est pas confirmée", async () => {
    const fetchMock = routesFiche(() => erreurApi(401, "STEP_UP_REQUIRED"));
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user);
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );
    const confirmation = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.click(
      within(confirmation).getByRole("button", { name: "Annuler" }),
    );
    expect(
      await screen.findByText(
        "Votre identité n'a pas été confirmée : le rôle n'a pas été attribué.",
      ),
    ).toBeInTheDocument();
    expect(
      fetchMock.mock.calls.filter(([, init]) => init?.method === "POST"),
    ).toHaveLength(1);
    // La saisie est restée en place.
    expect(
      within(dialogue).getByRole("combobox", { name: /^Rôle/ }),
    ).toHaveTextContent("Directeur");
  });

  it("traduit un refus d'escalade de privilèges sans message brut serveur", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      reponseRolesMembre([]),
      ...reponsesCatalogue(),
      erreurApi(403, "PRIVILEGE_ESCALATION"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    await screen.findByText("Aucun rôle attribué");
    await user.click(
      screen.getByRole("button", { name: "Attribuer un rôle" }),
    );
    const dialogue = await screen.findByRole("dialog");
    await user.click(
      await within(dialogue).findByRole("combobox", { name: /^Rôle/ }),
    );
    await user.click(
      await screen.findByRole("option", { name: "Directeur" }),
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    expect(
      await within(dialogue).findByText(
        "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("signale un rôle secondaire non applicable à l'établissement", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      reponseRolesMembre([]),
      ...reponsesCatalogue(),
      erreurApi(422, "ROLE_NOT_APPLICABLE"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    await screen.findByText("Aucun rôle attribué");
    await user.click(
      screen.getByRole("button", { name: "Attribuer un rôle" }),
    );
    const dialogue = await screen.findByRole("dialog");
    await user.click(
      await within(dialogue).findByRole("combobox", { name: /^Rôle/ }),
    );
    await user.click(
      await screen.findByRole("option", { name: "Surveillant" }),
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    expect(
      await within(dialogue).findByText(
        "Ce rôle ne se donne pas dans une école comme la vôtre : elle n'a pas de secondaire, ou n'est pas privée.",
      ),
    ).toBeInTheDocument();
  });

  it("ramène à la connexion si la session expire pendant l'attribution", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      reponseRolesMembre([]),
      ...reponsesCatalogue(),
      erreurApi(401, "SESSION_INVALID"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);

    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    await screen.findByText("Aucun rôle attribué");
    await user.click(
      screen.getByRole("button", { name: "Attribuer un rôle" }),
    );
    const dialogue = await screen.findByRole("dialog");
    await user.click(
      await within(dialogue).findByRole("combobox", { name: /^Rôle/ }),
    );
    await user.click(
      await screen.findByRole("option", { name: "Directeur" }),
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("explique un refus et propose de réessayer après une panne sur les rôles", async () => {
    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      erreurApi(403, "FORBIDDEN"),
    );
    const user = userEvent.setup({ delay: null });
    const premier = rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(
      await screen.findByText(
        "Vous n'avez pas la permission requise pour consulter les rôles de ce membre.",
      ),
    ).toBeInTheDocument();
    premier.unmount();

    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, []),
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_roles_1"),
      reponseRolesMembre([ROLE_DIRECTEUR]),
    );
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(await screen.findByText("req_roles_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      (await screen.findAllByText("Directeur")).length,
    ).toBeGreaterThan(0);
    expect(fetchMock.mock.calls[3]?.[0]).toBe(`/api/users/${USER_ID}/roles`);
  });

  it("signale le propriétaire et désactive l'attribution pour un membre inactif", async () => {
    installerFetch(
      ...reponsesFiche({ ...OWNER, status: "active" }, []),
      reponseRolesMembre([], true),
    );
    const user = userEvent.setup({ delay: null });
    const premier = rendreEcran(<FicheUtilisateur userId={OWNER_ID} />, GESTION);
    await screen.findByRole("heading", { name: OWNER.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(
      await screen.findByText("Aucun rôle attribué"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/il détient l'ensemble des permissions, en plus/),
    ).toBeInTheDocument();
    premier.unmount();

    installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "suspended" }, []),
      reponseRolesMembre([ROLE_ANCIEN_DESACTIVE]),
    );
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, GESTION);
    await screen.findByRole("heading", { name: MEMBRE.email });
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(await screen.findByText("Rôle désactivé")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Attribuer un rôle" }),
    ).toBeDisabled();
    expect(
      screen.getByText(
        "Un rôle ne peut être attribué qu'à un membre actif de l'établissement.",
      ),
    ).toBeInTheDocument();
  });

  it("présélectionne le rôle de ?role=… dans le dialogue d'attribution", async () => {
    installerFetchRoutes((url) => {
      if (url === `/api/users/${USER_ID}`) {
        return reponse(200, { user: { ...MEMBRE, status: "active" } });
      }
      if (url === `/api/users/${USER_ID}/sessions`) {
        return reponse(200, { sessions: [] });
      }
      if (url === `/api/users/${USER_ID}/roles`) {
        return reponseRolesMembre([]);
      }
      if (url === "/api/roles") {
        return reponse(200, { roles: ROLES_SYSTEME });
      }
      if (url === "/api/roles/custom") {
        return reponse(200, { roles: ROLES_PERSONNALISES });
      }
      return undefined;
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(
      <FicheUtilisateur userId={USER_ID} roleInitial="SURVEILLANT" />,
    );

    const dialogue = await screen.findByRole("dialog");
    expect(
      screen.getByRole("tab", {
        name: "Rôles",
        selected: true,
        hidden: true,
      }),
    ).toBeInTheDocument();
    expect(
      await within(dialogue).findByRole("region", { name: "Portée du rôle" }),
    ).toBeInTheDocument();
    expect(
      within(dialogue).getAllByText("Surveillant").length,
    ).toBeGreaterThan(0);
    await user.click(
      within(dialogue).getByRole("button", { name: "Annuler" }),
    );
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });
});
