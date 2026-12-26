import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RolesSysteme } from "@/features/roles/roles-systeme";

/**
 * Écran Rôles système (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9) : liste en
 * lecture seule des rôles système de tenant avec leurs permissions, badge
 * « Secondaire uniquement », rôle PERSONNEL sans permission implicite, session
 * invalide ramenée à la connexion, panne réessayable. Aucune donnée réelle ;
 * identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const ROLES = [
  {
    code: "DIRECTEUR",
    name: "Directeur",
    description: "Direction de l'école fondamentale.",
    secondary_only: false,
    permissions: ["audit.read", "payroll.approve"],
  },
  {
    code: "PERSONNEL",
    name: "Personnel",
    description: "Aucun accès implicite.",
    secondary_only: false,
    permissions: [],
  },
  {
    code: "SURVEILLANT",
    name: "Surveillant",
    description: "Surveillance des présences du secondaire.",
    secondary_only: true,
    permissions: ["attendance.read"],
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

describe("RolesSysteme", () => {
  it("affiche les rôles système, leur restriction secondaire et leurs permissions", async () => {
    const fetchMock = installerFetch(reponse(200, { roles: ROLES }));
    const user = userEvent.setup();
    render(<RolesSysteme />);

    expect(await screen.findByText("Directeur")).toBeInTheDocument();
    expect(screen.queryByText("DIRECTEUR")).not.toBeInTheDocument();
    expect(screen.getByText("Surveillant")).toBeInTheDocument();
    expect(screen.getByText("Personnel")).toBeInTheDocument();
    expect(
      screen.getByText(/3 rôles système sont fournis prêts à l'emploi/),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/roles");

    // Badge « Secondaire uniquement » porté par le seul rôle secondaire.
    const badges = screen.getAllByText("Secondaire uniquement");
    expect(badges).toHaveLength(1);
    expect(badges[0]?.closest("article")?.textContent).toContain("Surveillant");

    // Le rôle sans permission est explicite.
    expect(
      screen.getByText("Aucune permission implicite."),
    ).toBeInTheDocument();

    // Les permissions sont consultables dans un détail repliable.
    await user.click(screen.getByText("Permissions (2)"));
    expect(screen.getByText("audit.read")).toBeInTheDocument();
    expect(screen.getByText("payroll.approve")).toBeInTheDocument();

    // En français d'abord, rangées par domaine.
    expect(screen.getByText("Consulter le journal d'audit")).toBeInTheDocument();
    expect(screen.getByText("Approuver une paie")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Rôles personnalisés" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/roles/personnalises");
  });

  it("ne montre pas un droit que rien ne regarde", async () => {
    installerFetch(
      reponse(200, {
        roles: [{ ...ROLES[0]!, permissions: ["exam.publish", "grade.publish"] }],
      }),
    );
    const user = userEvent.setup();
    render(<RolesSysteme />);
    await user.click(await screen.findByText("Permissions (1)"));
    expect(screen.getByText("Publier les notes")).toBeInTheDocument();
    expect(screen.queryByText("exam.publish")).not.toBeInTheDocument();
  });

  it("dit quels rôles imposent le second facteur, d'après le serveur", async () => {
    installerFetch(
      reponse(200, {
        roles: ROLES.map((role, rang) => ({ ...role, mfa_required: rang === 0 })),
      }),
    );
    render(<RolesSysteme />);
    await screen.findByText(ROLES[0]!.name);
    const marques = screen.getAllByText("Second facteur obligatoire");
    expect(marques).toHaveLength(1);
    expect(marques[0]?.closest("article")?.textContent).toContain(ROLES[0]!.name);
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<RolesSysteme />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("propose de réessayer quand le chargement des rôles échoue", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_roles_1"),
      reponse(200, { roles: ROLES }),
    );
    const user = userEvent.setup();
    render(<RolesSysteme />);

    expect(await screen.findByText("req_roles_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("Directeur")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
