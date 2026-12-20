import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RolesPersonnalises } from "@/features/roles/roles-personnalises";

/**
 * Écran des rôles personnalisés (US-03-02, US-03-03, FR-IAM-005, FR-IAM-008,
 * UX-IAM-04) : liste des rôles composés par l'établissement avec état,
 * utilisation, permissions sélectionnées et portée (« Établissement » ou
 * cibles restreintes), navigation vers la création et l'éditeur, état vide,
 * session invalide ramenée à la connexion, panne réessayable. Aucune donnée
 * réelle ; identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const ROLE_ID = "0195f0a0-0000-7000-8000-000000000001";
const ROLE_ID_2 = "0195f0a0-0000-7000-8000-000000000002";
const ROLE_ID_3 = "0195f0a0-0000-7000-8000-000000000003";
const CAMPUS_ID = "0195f0a0-0000-7000-8000-0000000000a1";

const ROLES = [
  {
    id: ROLE_ID,
    code: "SURVEILLANT_ADJOINT",
    name: "Surveillant adjoint",
    description: "Aide à la surveillance des présences.",
    active: true,
    scope: "tenant",
    scopes: [],
    permissions: ["attendance.read", "student.read"],
    used: true,
    used_count: 2,
    created_at: "2026-12-20T10:00:00Z",
    updated_at: "2026-12-20T10:00:00Z",
  },
  {
    id: ROLE_ID_2,
    code: "BIBLIO_AIDE",
    name: "Aide bibliothèque",
    description: "Prêt et retour des ouvrages.",
    active: false,
    scope: "tenant",
    scopes: [],
    permissions: ["library.read"],
    used: false,
    used_count: 0,
    created_at: "2026-12-19T08:00:00Z",
    updated_at: "2026-12-19T08:00:00Z",
  },
];

const ROLE_RESTREINT = {
  id: ROLE_ID_3,
  code: "SURVEILLANT_ZONE",
  name: "Surveillant de zone",
  description: "Surveillance limitée à un campus et à tous les grades.",
  active: true,
  scope: "restricted",
  scopes: [
    { type: "campus", id: CAMPUS_ID },
    { type: "grade", id: null },
  ],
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

describe("RolesPersonnalises", () => {
  it("affiche les rôles, leur état, leur utilisation et la portée Établissement", async () => {
    const fetchMock = installerFetch(reponse(200, { roles: ROLES }));
    const user = userEvent.setup();
    render(<RolesPersonnalises />);

    expect(await screen.findByText("Surveillant adjoint")).toBeInTheDocument();
    expect(screen.getByText("SURVEILLANT_ADJOINT")).toBeInTheDocument();
    expect(screen.getByText("Aide bibliothèque")).toBeInTheDocument();
    expect(screen.getByText("BIBLIO_AIDE")).toBeInTheDocument();
    expect(
      screen.getByText(
        /2 rôles personnalisés : permissions de tenant uniquement, portée Établissement ou restreinte\./,
      ),
    ).toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/roles/custom");

    // État, utilisation et portée de chaque rôle.
    const cartes = screen.getAllByRole("article");
    expect(cartes).toHaveLength(2);
    expect(cartes[0]?.textContent).toContain("Actif");
    expect(cartes[0]?.textContent).toContain("Utilisé (2)");
    expect(cartes[0]?.textContent).toContain("Établissement");
    expect(cartes[0]?.textContent).toContain("attendance.read");
    expect(cartes[0]?.textContent).toContain("student.read");
    expect(cartes[0]?.textContent).toContain(
      "Permissions sélectionnées (2) — portée : Établissement",
    );
    expect(cartes[1]?.textContent).toContain("Désactivé");
    expect(cartes[1]?.textContent).toContain("Non utilisé");
    expect(cartes[1]?.textContent).toContain("library.read");

    await user.click(screen.getByRole("button", { name: "Créer un rôle" }));
    expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises/nouveau");

    const ouvrir = screen.getAllByRole("button", { name: "Ouvrir" });
    await user.click(ouvrir[0] as HTMLElement);
    expect(naviguerMock).toHaveBeenCalledWith(
      `/roles/personnalises/${ROLE_ID}`,
    );

    await user.click(
      screen.getByRole("button", { name: "Voir les rôles système" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/roles");

    await user.click(
      screen.getByRole("button", { name: "Retour à mon espace" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it("affiche la portée restreinte d'un rôle limité à des cibles", async () => {
    installerFetch(reponse(200, { roles: [ROLE_RESTREINT] }));
    render(<RolesPersonnalises />);

    const carte = await screen.findByRole("article");
    expect(carte.textContent).toContain("Campus (0195f0a0-0000-7000-8000-0000000000a1)");
    expect(carte.textContent).toContain("Grade");
    expect(carte.textContent).toContain(
      "Permissions sélectionnées (1) — portée : Campus (0195f0a0-0000-7000-8000-0000000000a1), Grade",
    );
    expect(carte.textContent).not.toContain("Établissement");
  });

  it("propose de créer un premier rôle quand aucun rôle n'existe", async () => {
    installerFetch(reponse(200, { roles: [] }));
    const user = userEvent.setup();
    render(<RolesPersonnalises />);

    expect(
      await screen.findByText("Aucun rôle personnalisé"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Aucun rôle personnalisé n'est encore défini pour votre établissement.",
      ),
    ).toBeInTheDocument();

    const creer = screen.getAllByRole("button", { name: "Créer un rôle" });
    expect(creer).toHaveLength(2);
    await user.click(creer[1] as HTMLElement);
    expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises/nouveau");
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<RolesPersonnalises />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("propose de réessayer quand le chargement des rôles échoue", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_roles_perso_1"),
      reponse(200, { roles: ROLES }),
    );
    const user = userEvent.setup();
    render(<RolesPersonnalises />);

    expect(await screen.findByText("req_roles_perso_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("Surveillant adjoint")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
