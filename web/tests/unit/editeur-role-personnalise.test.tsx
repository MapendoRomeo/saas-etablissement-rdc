import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EditeurRolePersonnalise } from "@/features/roles/editeur-role-personnalise";

/**
 * Éditeur de rôle personnalisé (US-03-02, FR-IAM-005, UX-IAM-05) : matrix de
 * permissions de tenant avec récapitulatif des permissions sélectionnées et de
 * leur portée, validation locale et serveur, création puis redirection vers
 * l'éditeur, modification avec code immuable, activation/désactivation,
 * suppression d'un rôle non utilisé et suppression contrôlée d'un rôle
 * utilisé (saisie exacte du code), rôle introuvable, session expirée.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const ROLE_ID = "0195f0a0-0000-7000-8000-000000000001";
const ROLE_CREE_ID = "0195f0a0-0000-7000-8000-000000000009";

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

const ROLE = {
  id: ROLE_ID,
  code: "SURVEILLANT_ADJOINT",
  name: "Surveillant adjoint",
  description: "Aide à la surveillance des présences.",
  active: true,
  scope: "tenant",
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
      reponse(200, { permissions: PERMISSIONS }),
      reponse(201, { role: roleCree }),
    );
    const user = userEvent.setup();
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

    await user.type(screen.getByLabelText(/Nom du rôle/), "Surveillant adjoint 2");
    await user.type(
      screen.getByLabelText(/Code du rôle/),
      "surveillant_adjoint_2",
    );
    await user.type(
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
    });
  });

  it("signale un code déjà utilisé par l'établissement", async () => {
    const fetchMock = installerFetch(
      reponse(200, { permissions: PERMISSIONS }),
      erreurApi(409, "ROLE_CODE_TAKEN"),
    );
    const user = userEvent.setup();
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Permissions de l'établissement");
    await user.type(screen.getByLabelText(/Nom du rôle/), "Surveillant adjoint");
    await user.type(screen.getByLabelText(/Code du rôle/), "SURVEILLANT_ADJOINT");
    await user.type(screen.getByLabelText(/^Description/), "Description du rôle.");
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
      reponse(200, { permissions: PERMISSIONS }),
      erreurApi(422, "VALIDATION_ERROR", [
        "name : Ce nom est réservé à un rôle système.",
        "code : Ce code de rôle est réservé à un rôle système.",
      ]),
    );
    const user = userEvent.setup();
    render(<EditeurRolePersonnalise />);

    await screen.findByText("Permissions de l'établissement");
    await user.type(screen.getByLabelText(/Nom du rôle/), "Directeur");
    await user.type(screen.getByLabelText(/Code du rôle/), "DIRECTEUR");
    await user.type(screen.getByLabelText(/^Description/), "Description du rôle.");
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
    const user = userEvent.setup();
    render(<EditeurRolePersonnalise />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });
});

describe("EditeurRolePersonnalise — modification", () => {
  function reponsesChargement(role: unknown = ROLE) {
    return [
      reponse(200, { permissions: PERMISSIONS }),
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
    const user = userEvent.setup();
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
    await user.type(champNom, "Surveillant adjoint principal");
    const champDescription = screen.getByLabelText(/^Description/);
    await user.clear(champDescription);
    await user.type(champDescription, "Surveillance renforcée des présences.");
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
    });
    expect(corps).not.toHaveProperty("code");
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("désactive puis réactive le rôle", async () => {
    const fetchMock = installerFetch(
      ...reponsesChargement(),
      reponse(200, { role: { ...ROLE, active: false } }),
      reponse(200, { role: { ...ROLE, active: true } }),
    );
    const user = userEvent.setup();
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
    const user = userEvent.setup();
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
    const user = userEvent.setup();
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

  it("affiche un état introuvable pour un rôle inexistant ou hors établissement", async () => {
    installerFetch(
      reponse(200, { permissions: PERMISSIONS }),
      erreurApi(404, "ROLE_NOT_FOUND"),
    );
    const user = userEvent.setup();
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
