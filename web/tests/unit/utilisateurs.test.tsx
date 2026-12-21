import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FicheUtilisateur } from "@/features/utilisateurs/fiche-utilisateur";
import { FormulaireInvitation } from "@/features/utilisateurs/formulaire-invitation";
import { ListeUtilisateurs } from "@/features/utilisateurs/liste-utilisateurs";

/**
 * Écrans du cycle de vie des utilisateurs (US-03-05, FR-IAM-001, FR-IAM-011,
 * FR-IAM-013, FR-IAM-015, UX-IAM-01/02/03) : liste filtrable avec invitations
 * en attente, formulaire d'invitation (validation, rôles système et
 * personnalisés, succès avec ou sans e-mail, jeton jamais affiché), fiche
 * utilisateur (onglets, désactivation, archivage avec saisie de l'e-mail,
 * révocation des sessions, dernier administrateur actif, session expirée,
 * utilisateur introuvable). Aucune donnée réelle ; identifiants synthétiques.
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

function reponse(status: number, corps: unknown): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(),
    json: async () => corps,
  } as Response;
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

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
});

/* -------------------------------------------------------------------------- */
/* Liste des utilisateurs (UX-IAM-01)                                         */
/* -------------------------------------------------------------------------- */

describe("ListeUtilisateurs", () => {
  it("affiche membres, statuts et invitations en attente, puis navigue", async () => {
    const fetchMock = installerFetch(
      reponse(200, {
        users: [OWNER, MEMBRE],
        invitations: [{ ...INVITATION, token: "jeton-qui-ne-doit-pas-etre-affiche" }],
      }),
    );
    const user = userEvent.setup();
    render(<ListeUtilisateurs />);

    expect(
      (await screen.findAllByText(OWNER.email)).length,
    ).toBeGreaterThan(0);
    expect(screen.getAllByText(MEMBRE.email).length).toBeGreaterThan(0);
    expect(
      screen.getByText("2 membres dans l'établissement. Les rôles détaillés de chaque membre seront attribuables depuis sa fiche (US-03-06)."),
    ).toBeInTheDocument();

    // Statuts et rôle propriétaire.
    expect(screen.getAllByText("Actif").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Propriétaire").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Désactivé").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Jamais").length).toBeGreaterThan(0);

    // Invitations en attente, sans jeton affiché.
    expect(
      screen.getByRole("heading", { name: "Invitations en attente (1)" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText(INVITATION.email).length).toBeGreaterThan(0);
    expect(screen.getAllByText("ENSEIGNANT").length).toBeGreaterThan(0);
    expect(screen.queryByText(/jeton-qui-ne-doit-pas/)).not.toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/users");

    await user.click(
      screen.getByRole("button", { name: "Inviter un utilisateur" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith(
      "/administration/utilisateurs/inviter",
    );

    const ouvrir = screen.getAllByRole("button", { name: "Ouvrir la fiche" });
    expect(ouvrir.length).toBeGreaterThan(0);
    await user.click(ouvrir[0] as HTMLElement);
    expect(naviguerMock).toHaveBeenCalledWith(
      `/administration/utilisateurs/${OWNER_ID}`,
    );

    await user.click(
      screen.getByRole("button", { name: "Retour à mon espace" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it("filtre les membres par statut et affiche l'état vide des invitations", async () => {
    installerFetch(reponse(200, { users: [OWNER, MEMBRE], invitations: [] }));
    const user = userEvent.setup();
    render(<ListeUtilisateurs />);

    expect(
      (await screen.findAllByText(OWNER.email)).length,
    ).toBeGreaterThan(0);
    expect(
      screen.getByText("Aucune invitation en attente"),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("combobox", { name: "Filtrer par statut" }),
    );
    await user.click(await screen.findByRole("option", { name: "Désactivé" }));

    await waitFor(() => {
      expect(screen.queryAllByText(OWNER.email)).toHaveLength(0);
    });
    expect(screen.getAllByText(MEMBRE.email).length).toBeGreaterThan(0);
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<ListeUtilisateurs />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("explique un refus de permission et propose de réessayer après une panne", async () => {
    installerFetch(erreurApi(403, "FORBIDDEN"));
    const premier = render(<ListeUtilisateurs />);

    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.",
      ),
    ).toBeInTheDocument();
    premier.unmount();

    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_users_1"),
      reponse(200, { users: [OWNER], invitations: [] }),
    );
    const user = userEvent.setup();
    render(<ListeUtilisateurs />);

    expect(await screen.findByText("req_users_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      (await screen.findAllByText(OWNER.email)).length,
    ).toBeGreaterThan(0);
    expect(fetchMock).toHaveBeenCalledTimes(2);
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
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

    const champEmail = await screen.findByLabelText(/Adresse e-mail/);
    await user.type(champEmail, "  invite@example.rdc  ");

    // Les rôles système et le rôle personnalisé actif sont proposés ; le
    // rôle personnalisé désactivé est exclu.
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    expect(await screen.findByRole("option", { name: "Directeur (DIRECTEUR)" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Surveillant (SURVEILLANT)" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Aide bibliothèque (BIBLIO_AIDE)" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Ancien rôle/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: "Directeur (DIRECTEUR)" }));

    // Aperçu avant envoi.
    expect(
      screen.getByRole("heading", { name: "Aperçu de l'invitation" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Directeur (DIRECTEUR)").length).toBeGreaterThan(0);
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

  it("signale un enregistrement sans envoi d'e-mail", async () => {
    installerFetch(
      ...reponsesRoles(),
      reponse(201, {
        invitation: { ...INVITATION, status: "pending" },
        invitation_email_sent: false,
      }),
    );
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

    await user.type(
      await screen.findByLabelText(/Adresse e-mail/),
      "invite@example.rdc",
    );
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(
      await screen.findByRole("option", { name: "Surveillant (SURVEILLANT)" }),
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
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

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

    await user.type(champEmail, "pas-une-adresse");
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
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

    await user.type(
      await screen.findByLabelText(/Adresse e-mail/),
      "invite@example.rdc",
    );
    await user.click(screen.getByRole("combobox", { name: /^Rôle/ }));
    await user.click(
      await screen.findByRole("option", { name: "Directeur (DIRECTEUR)" }),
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
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

    await user.click(await screen.findByRole("combobox", { name: /^Rôle/ }));
    expect(
      await screen.findByRole("option", { name: "Directeur (DIRECTEUR)" }),
    ).toBeInTheDocument();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<FormulaireInvitation />);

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

describe("FicheUtilisateur", () => {
  it("affiche l'identité, les sessions actives et les onglets", async () => {
    const fetchMock = installerFetch(
      ...reponsesFiche({ ...MEMBRE, status: "active" }, [SESSION_1, SESSION_2]),
    );
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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

    // Onglet Rôles.
    await user.click(screen.getByRole("tab", { name: "Rôles" }));
    expect(
      screen.getByRole("tabpanel").textContent,
    ).toContain("US-03-06");

    // Onglet Audit.
    await user.click(screen.getByRole("tab", { name: "Audit" }));
    expect(screen.getByRole("tabpanel").textContent).toContain(
      "journal d'audit",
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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={OWNER_ID} />);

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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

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
    const premier = render(<FicheUtilisateur userId={USER_ID} />);
    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    premier.unmount();

    installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_fiche_1"),
      ...reponsesFiche(),
    );
    const user = userEvent.setup();
    render(<FicheUtilisateur userId={USER_ID} />);

    expect(await screen.findByText("req_fiche_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByRole("heading", { name: MEMBRE.email }),
    ).toBeInTheDocument();
  });
});
