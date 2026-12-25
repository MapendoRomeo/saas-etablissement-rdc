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
 * personnalisé dans une portée, retrait confirmé avec effet immédiat,
 * désactivation, archivage avec saisie de l'e-mail, révocation des sessions,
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
  assigned_at: "2026-12-20T10:00:00Z",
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
      ["Utilisateur", "email"],
      ["Utilisateur", "-email"],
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
      role_code: "DIRECTEUR",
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

describe("FicheUtilisateur", () => {
  it("affiche l'identité, les sessions actives et les onglets", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1, SESSION_2]),
      reponseRolesMembre([ROLE_DIRECTEUR, ROLE_BIBLIO_RESTREINT]),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    expect(panneauRoles.textContent).toContain(OWNER_ID);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    expect(
      screen.getByRole("button", { name: "Désactiver le compte" }),
    ).toBeDisabled();
  });

  it("garde le dialogue ouvert avec le refus du dernier administrateur actif", async () => {
    installerFetch(
      ...reponsesFiche({ ...OWNER, status: "active" }, []),
      erreurApi(409, "LAST_ACTIVE_ADMIN"),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={OWNER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    const premier = rendreEcran(<FicheUtilisateur userId={USER_ID} />);
    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    premier.unmount();

    installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_fiche_1"),
      ...reponsesFiche(),
    );
    const user = userEvent.setup({ delay: null });
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    expect(screen.getAllByText(OWNER_ID).length).toBeGreaterThan(0);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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

    expect(
      screen.getByRole("heading", { name: "Portée de l'attribution" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Portée du rôle : Tous les grades/),
    ).toBeInTheDocument();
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
        "Sélectionnez au moins une cible couverte par le rôle.",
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
  function routesFiche(attribution: (init: RequestInit) => Response) {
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
      if (url === "/api/roles") return reponse(200, { roles: ROLES_SYSTEME });
      if (url === "/api/roles/custom") return reponse(200, { roles: [] });
      if (url === "/api/auth/step-up") {
        return reponse(200, { verified: true, expires_in: 300 });
      }
      if (url.startsWith("/api/v1/academics/classes?")) {
        return reponse(200, { items: [CLASSE_A, CLASSE_B] });
      }
      if (url === `/api/v1/academics/classes/${CLASSE_B.id}`) {
        return reponse(200, CLASSE_B);
      }
      return undefined;
    });
  }

  async function ouvrirAttribution(
    user: ReturnType<typeof userEvent.setup>,
    permissions: string[] = [],
  ) {
    rendreEcran(<FicheUtilisateur userId={USER_ID} />, {
      session: { permissions },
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

  it("limite un rôle à une classe choisie par son nom", async () => {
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

    await user.click(
      within(dialogue).getByRole("combobox", { name: /^Portée/ }),
    );
    await user.click(
      await screen.findByRole("option", {
        name: "Portée restreinte (type de cible)",
      }),
    );
    // Sans choix, tout le type est couvert, et l'écran le dit.
    const champ = await within(dialogue).findByLabelText("Classe visée");
    expect(champ).toHaveAttribute("placeholder", "Toutes les classes");
    expect(dialogue.textContent).toContain(
      "Portée attribuée :Toutes les classes",
    );

    await user.type(champ, "6e b");
    await user.click(await screen.findByRole("option", { name: /6e B/ }));
    expect(champ).toHaveValue("6e B");
    await waitFor(() => {
      expect(dialogue.textContent).toContain("Portée attribuée :Classe 6e B");
    });
    expect(dialogue.textContent).not.toContain(CLASSE_B.id);

    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );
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

  it("change de type sans garder l'ancienne cible, et n'en demande pas pour l'école", async () => {
    let envoye: unknown = null;
    routesFiche((init) => {
      envoye = JSON.parse(String(init.body));
      return reponse(201, { assignment: ROLE_DIRECTEUR });
    });
    const user = userEvent.setup({ delay: null });
    const dialogue = await ouvrirAttribution(user, ["academic.class.read"]);
    await user.click(
      within(dialogue).getByRole("combobox", { name: /^Portée/ }),
    );
    await user.click(
      await screen.findByRole("option", {
        name: "Portée restreinte (type de cible)",
      }),
    );
    await user.click(await within(dialogue).findByLabelText("Classe visée"));
    await user.click(await screen.findByRole("option", { name: /6e A/ }));

    await user.click(
      within(dialogue).getByRole("combobox", { name: /^Type de cible/ }),
    );
    await user.click(await screen.findByRole("option", { name: "École" }));
    expect(within(dialogue).queryByLabelText(/visée/)).not.toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );
    await waitFor(() => {
      expect(envoye).toEqual({
        role_code: "DIRECTEUR",
        scopes: [{ type: "school", id: null }],
      });
    });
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
      [`/api/users/${USER_ID}/roles`, { role_code: "DIRECTEUR" }],
      [
        "/api/auth/step-up",
        { password: "secret-de-test", action: "role.assign" },
      ],
      [`/api/users/${USER_ID}/roles`, { role_code: "DIRECTEUR" }],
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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    expect(
      within(dialogue).getByText(/Rôle réservé au secondaire/),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Attribuer le rôle" }),
    );

    expect(
      await within(dialogue).findByText(
        "Ce rôle est réservé au secondaire, or l'établissement n'a pas de niveau secondaire activé.",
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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);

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
    const premier = rendreEcran(<FicheUtilisateur userId={USER_ID} />);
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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);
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
    const premier = rendreEcran(<FicheUtilisateur userId={OWNER_ID} />);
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
    rendreEcran(<FicheUtilisateur userId={USER_ID} />);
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
      await within(dialogue).findByRole("heading", {
        name: "Portée de l'attribution",
      }),
    ).toBeInTheDocument();
    expect(
      within(dialogue).getAllByText("Surveillant").length,
    ).toBeGreaterThan(0);
    expect(
      within(dialogue).getByText(/Rôle réservé au secondaire/),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Annuler" }),
    );
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });
});
