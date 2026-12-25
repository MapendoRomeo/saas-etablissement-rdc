import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EditeurRolePersonnalise } from "@/features/roles/editeur-role-personnalise";

/**
 * Éditeur de rôle personnalisé (US-03-02, US-03-03, US-03-04, FR-IAM-005,
 * FR-IAM-006, FR-IAM-008, UX-IAM-05) : matrice de permissions de tenant avec
 * récapitulatif des permissions sélectionnées et de la portée (Établissement
 * ou cibles école, campus, niveau, grade, section, classe), anti-escalade
 * (permissions non détenues désactivées et signalées, refus serveur
 * `PRIVILEGE_ESCALATION`), validation locale et serveur, création puis
 * redirection vers l'éditeur, modification avec code immuable,
 * activation/désactivation, suppression d'un rôle non utilisé et suppression
 * contrôlée d'un rôle utilisé (saisie exacte du code), rôle introuvable,
 * session expirée.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const ROLE_ID = "0195f0a0-0000-7000-8000-000000000001";
const ROLE_CREE_ID = "0195f0a0-0000-7000-8000-000000000009";
const CAMPUS_ID = "0195f0a0-0000-7000-8000-0000000000a1";
const GRADE_ID = "0195f0a0-0000-7000-8000-0000000000b1";
const CLASSE_ID = "0195f0a0-0000-7000-8000-0000000000b2";

const PERMISSIONS = [
  {
    code: "attendance.read",
    domain: "attendance",
    description: "Consulter les présences.",
  },
  {
    code: "attendance.create",
    domain: "attendance",
    description: "Saisir les présences.",
  },
  {
    code: "student.read",
    domain: "student",
    description: "Consulter les élèves.",
  },
];

const ATTRIBUABLES = PERMISSIONS.map((permission) => permission.code);

/** Réponse du catalogue des permissions avec les codes attribuables fournis. */
function catalogue(attribuable: string[] = ATTRIBUABLES): Response {
  return reponse(200, { permissions: PERMISSIONS, attributable: attribuable });
}

const ROLE = {
  id: ROLE_ID,
  code: "SURVEILLANT_ADJOINT",
  name: "Surveillant adjoint",
  description: "Aide à la surveillance des présences.",
  active: true,
  scope: "tenant",
  scopes: [],
  permissions: ["attendance.read"],
  used: false,
  used_count: 0,
  created_at: "2026-12-20T10:00:00Z",
  updated_at: "2026-12-20T10:00:00Z",
};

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
  details: string[] = [],
  requestId?: string,
): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details,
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

/**
 * Remplit un champ d'un bloc. Chaque frappe redessine toute la matrice des
 * permissions : caractère par caractère, ces tests dépassaient leur délai sur
 * une machine chargée.
 */
async function remplir(
  user: ReturnType<typeof userEvent.setup>,
  champ: HTMLElement,
  texte: string,
) {
  await user.click(champ);
  await user.paste(texte);
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
});

describe("EditeurRolePersonnalise — création", () => {
  it("valide la saisie, affiche la portée des permissions et crée le rôle", async () => {
    const roleCree = {
      ...ROLE,
      id: ROLE_CREE_ID,
      code: "SURVEILLANT_ADJOINT_2",
      name: "Surveillant adjoint 2",
      description: "Aide renforcée à la surveillance.",
      permissions: ["attendance.read", "student.read"],
    };
    const fetchMock = installerFetch(
      catalogue(),
      reponse(201, { role: roleCree }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    expect(
      await screen.findByText("Permissions de l'établissement"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Aucune permission sélectionnée pour l'instant."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/permissions");

    // Soumission vide : erreurs locales, aucun appel de création.
    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));
    expect(
      await screen.findByText("Le nom du rôle est obligatoire."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Le code de rôle est obligatoire."),
    ).toBeInTheDocument();
    expect(screen.getByText("La description du rôle est obligatoire.")).toBeInTheDocument();
    expect(
      screen.getByText("Sélectionnez au moins une permission de tenant."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);

    await remplir(user, screen.getByLabelText(/Nom du rôle/), "Surveillant adjoint 2");
    await user.type(
      screen.getByLabelText(/Code du rôle/),
      "surveillant_adjoint_2",
    );
    await remplir(
      user,
      screen.getByLabelText(/^Description/),
      "Aide renforcée à la surveillance.",
    );

    // Le code saisi est normalisé en majuscules.
    expect(screen.getByLabelText(/Code du rôle/)).toHaveValue(
      "SURVEILLANT_ADJOINT_2",
    );

    await user.click(
      screen.getByRole("checkbox", { name: /student\.read/ }),
    );
    await user.click(
      screen.getByRole("checkbox", { name: /attendance\.read/ }),
    );

    // Récapitulatif : permissions sélectionnées et portée.
    expect(
      screen.getByText("Permissions sélectionnées (2)"),
    ).toBeInTheDocument();
    const recap = screen.getByText("Permissions sélectionnées (2)").closest("section");
    expect(recap?.textContent).toContain("Portée : Établissement");
    expect(recap?.textContent).toContain("student.read");
    expect(recap?.textContent).toContain("attendance.read");

    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));

    await waitFor(() => {
      expect(naviguerMock).toHaveBeenCalledWith(
        `/roles/personnalises/${ROLE_CREE_ID}`,
      );
    });

    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(url).toBe("/api/roles/custom");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      code: "SURVEILLANT_ADJOINT_2",
      name: "Surveillant adjoint 2",
      description: "Aide renforcée à la surveillance.",
      permissions: ["attendance.read", "student.read"],
      scopes: [],
    });
  });

  it("restreint la portée à des cibles, valide les identifiants et transmet les portées", async () => {
    const roleCree = {
      ...ROLE,
      id: ROLE_CREE_ID,
      code: "SURVEILLANT_ZONE",
      name: "Surveillant de zone",
      description: "Surveillance limitée à des cibles.",
      scope: "restricted",
      scopes: [
        { type: "grade", id: GRADE_ID },
        { type: "class", id: CLASSE_ID },
      ],
    };
    const fetchMock = installerFetch(
      catalogue(),
      reponse(201, { role: roleCree }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Portée du rôle");
    expect(screen.getByRole("checkbox", { name: "Grade" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Classe" })).not.toBeChecked();

    await remplir(user, screen.getByLabelText(/Nom du rôle/), "Surveillant de zone");
    await remplir(user, screen.getByLabelText(/Code du rôle/), "SURVEILLANT_ZONE");
    await remplir(
      user,
      screen.getByLabelText(/^Description/),
      "Surveillance limitée à des cibles.",
    );
    await user.click(
      screen.getByRole("checkbox", { name: /student\.read/ }),
    );

    await user.click(screen.getByRole("checkbox", { name: "Classe" }));
    await user.click(screen.getByRole("checkbox", { name: "Grade" }));
    await remplir(
      user,
      screen.getByLabelText("Identifiant Classe (facultatif)"),
      "pas-un-uuid",
    );

    // Identifiant invalide : erreur locale, aucun appel de création.
    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));
    expect(
      await screen.findByText(
        "L'identifiant de la portée « Classe » n'est pas un identifiant valide (UUID attendu).",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);

    const champClasse = screen.getByLabelText("Identifiant Classe (facultatif)");
    await user.clear(champClasse);
    await remplir(user, champClasse, CLASSE_ID);
    await remplir(
      user,
      screen.getByLabelText("Identifiant Grade (facultatif)"),
      GRADE_ID,
    );

    // Récapitulatif : portée restreinte triée par type (grade avant class).
    const recap = screen
      .getByText("Permissions sélectionnées (1)")
      .closest("section");
    expect(recap?.textContent).toContain(
      `Portée : Grade (${GRADE_ID}), Classe (${CLASSE_ID})`,
    );
    expect(recap?.textContent).not.toContain("Établissement");

    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));
    await waitFor(() => {
      expect(naviguerMock).toHaveBeenCalledWith(
        `/roles/personnalises/${ROLE_CREE_ID}`,
      );
    });

    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(url).toBe("/api/roles/custom");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      code: "SURVEILLANT_ZONE",
      name: "Surveillant de zone",
      description: "Surveillance limitée à des cibles.",
      permissions: ["student.read"],
      scopes: [
        { type: "grade", id: GRADE_ID },
        { type: "class", id: CLASSE_ID },
      ],
    });
  });

  it("signale un code déjà utilisé par l'établissement", async () => {
    const fetchMock = installerFetch(
      catalogue(),
      erreurApi(409, "ROLE_CODE_TAKEN"),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Permissions de l'établissement");
    await remplir(user, screen.getByLabelText(/Nom du rôle/), "Surveillant adjoint");
    await remplir(user, screen.getByLabelText(/Code du rôle/), "SURVEILLANT_ADJOINT");
    await remplir(user, screen.getByLabelText(/^Description/), "Description du rôle.");
    await user.click(
      screen.getByRole("checkbox", { name: /student\.read/ }),
    );
    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));

    expect(
      await screen.findByText(
        "Ce code est déjà utilisé par un autre rôle personnalisé de l'établissement.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("mappe les erreurs de validation serveur sur les champs", async () => {
    installerFetch(
      catalogue(),
      erreurApi(422, "VALIDATION_ERROR", [
        "name : Ce nom est réservé à un rôle système.",
        "code : Ce code de rôle est réservé à un rôle système.",
      ]),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Permissions de l'établissement");
    await remplir(user, screen.getByLabelText(/Nom du rôle/), "Directeur");
    await remplir(user, screen.getByLabelText(/Code du rôle/), "DIRECTEUR");
    await remplir(user, screen.getByLabelText(/^Description/), "Description du rôle.");
    await user.click(
      screen.getByRole("checkbox", { name: /student\.read/ }),
    );
    await user.click(screen.getByRole("button", { name: "Créer le rôle" }));

    expect(
      await screen.findByText("Ce nom est réservé à un rôle système."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Ce code de rôle est réservé à un rôle système."),
    ).toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("désactive les permissions non détenues et empêche leur sélection", async () => {
    installerFetch(catalogue(["attendance.read"]));
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Permissions de l'établissement");
    const caseDetenue = screen.getByRole("checkbox", {
      name: /attendance\.read/,
    });
    const caseNonDetenue = screen.getByRole("checkbox", {
      name: /student\.read/,
    });
    const caseAutreNonDetenue = screen.getByRole("checkbox", {
      name: /attendance\.create/,
    });
    expect(caseDetenue).toBeEnabled();
    expect(caseNonDetenue).toBeDisabled();
    expect(caseAutreNonDetenue).toBeDisabled();
    expect(
      screen.getAllByText(
        "Vous ne détenez pas cette permission : elle ne peut pas être sélectionnée.",
      ),
    ).toHaveLength(2);

    await user.click(caseNonDetenue);
    expect(caseNonDetenue).not.toBeChecked();
    expect(
      screen.getByText("Aucune permission sélectionnée pour l'instant."),
    ).toBeInTheDocument();

    await user.click(caseDetenue);
    expect(caseDetenue).toBeChecked();
    expect(
      screen.getByText("Permissions sélectionnées (1)"),
    ).toBeInTheDocument();
  });
});

describe("EditeurRolePersonnalise — modification", () => {
  function reponsesChargement(role: unknown = ROLE, attribuable?: string[]) {
    return [
      catalogue(attribuable),
      reponse(200, { role }),
    ];
  }

  it("charge le rôle, garde le code immuable et enregistre les modifications", async () => {
    const roleModifie = {
      ...ROLE,
      name: "Surveillant adjoint principal",
      description: "Surveillance renforcée des présences.",
      permissions: ["attendance.create", "attendance.read"],
    };
    const fetchMock = installerFetch(
      ...reponsesChargement(),
      reponse(200, { role: roleModifie }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    const champNom = await screen.findByDisplayValue("Surveillant adjoint");
    const champCode = screen.getByLabelText(/Code du rôle/);
    expect(champCode).toHaveValue("SURVEILLANT_ADJOINT");
    expect(champCode).toHaveAttribute("readonly");
    expect(
      screen.getByText("Le code d'un rôle personnalisé n'est pas modifiable."),
    ).toBeInTheDocument();

    // Les permissions existantes sont cochées et récapitulées.
    expect(
      screen.getByRole("checkbox", { name: /attendance\.read/ }),
    ).toBeChecked();
    expect(
      screen.getByRole("checkbox", { name: /student\.read/ }),
    ).not.toBeChecked();
    expect(
      screen.getByText("Permissions sélectionnées (1)"),
    ).toBeInTheDocument();

    await user.clear(champNom);
    await remplir(user, champNom, "Surveillant adjoint principal");
    const champDescription = screen.getByLabelText(/^Description/);
    await user.clear(champDescription);
    await remplir(user, champDescription, "Surveillance renforcée des présences.");
    await user.click(
      screen.getByRole("checkbox", { name: /attendance\.create/ }),
    );

    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );

    expect(
      await screen.findByText("Le rôle personnalisé a été enregistré."),
    ).toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(3);
    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(url).toBe(`/api/roles/custom/${ROLE_ID}`);
    expect(init.method).toBe("PUT");
    const corps = JSON.parse(String(init.body)) as Record<string, unknown>;
    expect(corps).toEqual({
      name: "Surveillant adjoint principal",
      description: "Surveillance renforcée des présences.",
      permissions: ["attendance.create", "attendance.read"],
      scopes: [],
    });
    expect(corps).not.toHaveProperty("code");
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("charge une portée restreinte et revient à Établissement en décochant les cibles", async () => {
    const roleRestreint = {
      ...ROLE,
      scope: "restricted",
      scopes: [{ type: "campus", id: CAMPUS_ID }],
    };
    const fetchMock = installerFetch(
      ...reponsesChargement(roleRestreint),
      reponse(200, { role: { ...ROLE, name: "Surveillant adjoint" } }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    const caseCampus = screen.getByRole("checkbox", { name: "Campus" });
    expect(caseCampus).toBeChecked();
    expect(
      screen.getByLabelText("Identifiant Campus (facultatif)"),
    ).toHaveValue(CAMPUS_ID);
    expect(document.body.textContent).toContain(
      `Portée : Campus (${CAMPUS_ID})`,
    );

    await user.click(caseCampus);
    expect(caseCampus).not.toBeChecked();
    expect(
      screen.queryByLabelText("Identifiant Campus (facultatif)"),
    ).not.toBeInTheDocument();
    const recap = screen
      .getByText("Permissions sélectionnées (1)")
      .closest("section");
    expect(recap?.textContent).toContain("Portée : Établissement");

    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );
    expect(
      await screen.findByText("Le rôle personnalisé a été enregistré."),
    ).toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(3);
    const [, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({
      name: "Surveillant adjoint",
      description: ROLE.description,
      permissions: ["attendance.read"],
      scopes: [],
    });
  });

  it("mappe les erreurs de portée de validation serveur", async () => {
    installerFetch(
      ...reponsesChargement(),
      erreurApi(422, "VALIDATION_ERROR", [
        "scopes : La portée grade figure plusieurs fois.",
      ]),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );

    expect(
      await screen.findByText("La portée grade figure plusieurs fois."),
    ).toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("désactive puis réactive le rôle", async () => {
    const fetchMock = installerFetch(
      ...reponsesChargement(),
      reponse(200, { role: { ...ROLE, active: false } }),
      reponse(200, { role: { ...ROLE, active: true } }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");

    await user.click(screen.getByRole("button", { name: /Désactiver le rôle/ }));
    expect(
      await screen.findByText("Le rôle personnalisé est désactivé."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Activer le rôle/ }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Activer le rôle/ }));
    expect(
      await screen.findByText("Le rôle personnalisé est activé."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Désactiver le rôle/ }),
    ).toBeInTheDocument();

    const appels = fetchMock.mock.calls.map((appel) => {
      const [url, init] = appel as [string, RequestInit];
      return `${init.method} ${url}`;
    });
    expect(appels[2]).toBe(
      `POST /api/roles/custom/${ROLE_ID}/deactivate`,
    );
    expect(appels[3]).toBe(`POST /api/roles/custom/${ROLE_ID}/activate`);
  });

  it("supprime un rôle non utilisé sans saisie de code", async () => {
    const fetchMock = installerFetch(
      ...reponsesChargement(),
      reponse(204, null),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    await user.click(screen.getByRole("button", { name: /Supprimer le rôle/ }));

    const dialogue = await screen.findByRole("alertdialog");
    expect(
      within(dialogue).getByText("Supprimer le rôle personnalisé"),
    ).toBeInTheDocument();
    expect(
      within(dialogue).getByText(/n'est utilisé par aucun utilisateur/),
    ).toBeInTheDocument();
    expect(within(dialogue).queryByRole("textbox")).not.toBeInTheDocument();

    await user.click(
      within(dialogue).getByRole("button", { name: "Supprimer le rôle" }),
    );

    await waitFor(() => {
      expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises");
    });
    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(init.method).toBe("DELETE");
    expect(url).toBe(`/api/roles/custom/${ROLE_ID}`);
  });

  it("exige la saisie exacte du code pour supprimer un rôle utilisé", async () => {
    const roleUtilise = { ...ROLE, used: true, used_count: 2 };
    const fetchMock = installerFetch(
      ...reponsesChargement(roleUtilise),
      erreurApi(409, "ROLE_IN_USE", ["2 invitations"]),
      reponse(204, null),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    expect(
      screen.getByText(/Ce rôle est utilisé \(2\)/),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Supprimer le rôle/ }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(
      within(dialogue).getByText(/Ce rôle est utilisé \(2\)/),
    ).toBeInTheDocument();

    const boutonConfirmer = within(dialogue).getByRole("button", {
      name: "Supprimer le rôle",
    });
    expect(boutonConfirmer).toBeDisabled();

    const champConfirmation = within(dialogue).getByRole("textbox");
    await user.type(champConfirmation, "MAUVAIS_CODE");
    expect(boutonConfirmer).toBeDisabled();

    await user.clear(champConfirmation);
    await user.type(champConfirmation, ROLE.code);
    expect(boutonConfirmer).toBeEnabled();

    // Premier essai : l'API refuse la suppression sans confirmation valide.
    await user.click(boutonConfirmer);
    expect(
      await within(dialogue).findByText(
        "Ce rôle est utilisé : désactivez-le ou confirmez sa suppression avec son code.",
      ),
    ).toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();

    // Second essai avec le code exact : suppression confirmée.
    await user.click(boutonConfirmer);
    await waitFor(() => {
      expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises");
    });

    const appelsDelete = fetchMock.mock.calls
      .filter((appel) => (appel[1] as RequestInit).method === "DELETE")
      .map((appel) => appel[0] as string);
    expect(appelsDelete).toEqual([
      `/api/roles/custom/${ROLE_ID}?confirmer=SURVEILLANT_ADJOINT`,
      `/api/roles/custom/${ROLE_ID}?confirmer=SURVEILLANT_ADJOINT`,
    ]);
  });

  it("bloque l'enregistrement tant qu'une permission non détenue figure dans le rôle", async () => {
    const roleAvecPermissionNonDetenue = {
      ...ROLE,
      permissions: ["attendance.read", "student.read"],
    };
    const fetchMock = installerFetch(
      ...reponsesChargement(roleAvecPermissionNonDetenue, ["attendance.read"]),
      reponse(200, { role: ROLE }),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    const caseNonDetenue = screen.getByRole("checkbox", {
      name: /student\.read/,
    });
    // Cochée (présente dans le rôle) mais non détenue : décochable, non
    // re-sélectionnable.
    expect(caseNonDetenue).toBeChecked();
    expect(caseNonDetenue).toBeEnabled();
    expect(
      screen.getByText(
        "Cette permission figure dans le rôle mais vous ne la détenez pas : retirez-la pour pouvoir enregistrer.",
      ),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );
    expect(
      await screen.findByText(
        "Vous ne pouvez sélectionner que des permissions que vous détenez. Retirez les permissions non détenues.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);

    await user.click(caseNonDetenue);
    expect(caseNonDetenue).not.toBeChecked();
    expect(caseNonDetenue).toBeDisabled();
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );
    expect(
      await screen.findByText("Le rôle personnalisé a été enregistré."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(3);
    const [, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toMatchObject({
      permissions: ["attendance.read"],
    });
  });

  it("mappe un refus d'escalade serveur sur les champs concernés", async () => {
    installerFetch(
      ...reponsesChargement(),
      erreurApi(403, "PRIVILEGE_ESCALATION", [
        "permissions : Un rôle ne peut contenir que des permissions que vous détenez.",
        "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée.",
      ]),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );

    expect(
      await screen.findByText(
        "Vous ne pouvez attribuer que des permissions que vous détenez.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "La portée demandée ne peut pas dépasser la portée qui vous est attribuée.",
      ),
    ).toBeInTheDocument();
    expect(document.body.textContent).not.toContain("Message serveur brut");
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("affiche un refus d'escalade générique sans détail serveur", async () => {
    installerFetch(
      ...reponsesChargement(),
      erreurApi(403, "PRIVILEGE_ESCALATION", [], "req_escalade_1"),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    await screen.findByDisplayValue("Surveillant adjoint");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer les modifications" }),
    );

    expect(
      await screen.findByText(
        "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale. (référence : req_escalade_1)",
      ),
    ).toBeInTheDocument();
    expect(document.body.textContent).not.toContain("Message serveur brut");
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("affiche un état introuvable pour un rôle inexistant ou hors établissement", async () => {
    installerFetch(
      catalogue(),
      erreurApi(404, "ROLE_NOT_FOUND"),
    );
    const user = userEvent.setup({ delay: null });
    render(<EditeurRolePersonnalise roleId={ROLE_ID} />);

    expect(
      await screen.findByText("Rôle personnalisé introuvable"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Retour aux rôles personnalisés" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises");
  });
});
