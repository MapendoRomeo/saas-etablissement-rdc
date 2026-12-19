import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EspaceTenant } from "@/features/auth/espace-tenant";

/**
 * Espace de l'établissement courant (US-02-04, UX-AUTH-02, B.11) : lecture de
 * la session vérifiée côté serveur, actions « Changer d'établissement » et
 * « Se déconnecter », session invalide ramenée à la connexion, panne
 * réessayable. Aucune donnée réelle ; identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const EMAIL = "directeur@ecole.rdc";

const ALPHA = {
  membership_id: "m-1",
  tenant_id: "t-1",
  tenant_name: "École Alpha",
};

const SESSION_COURANTE = {
  user_id: "u-1",
  email: EMAIL,
  tenant: ALPHA,
  memberships: [ALPHA],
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
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("EspaceTenant", () => {
  it("affiche l'établissement courant et ouvre l'écran de changement d'établissement", async () => {
    const fetchMock = installerFetch(reponse(200, SESSION_COURANTE));
    const user = userEvent.setup();
    render(<EspaceTenant />);

    expect(await screen.findByText("École Alpha")).toBeInTheDocument();
    expect(screen.getByText("Établissement actuel")).toBeInTheDocument();
    expect(screen.getByText(EMAIL)).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/session");

    await user.click(
      screen.getByRole("button", { name: "Changer d'établissement" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/connexion/etablissement");
  });

  it("ouvre la configuration de l'authentification multifacteur depuis l'espace", async () => {
    installerFetch(reponse(200, SESSION_COURANTE));
    const user = userEvent.setup();
    render(<EspaceTenant />);

    await user.click(
      await screen.findByRole("button", {
        name: "Authentification multifacteur",
      }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/mfa/configuration");
  });

  it("ouvre le catalogue des rôles système depuis l'espace", async () => {
    installerFetch(reponse(200, SESSION_COURANTE));
    const user = userEvent.setup();
    render(<EspaceTenant />);

    await user.click(
      await screen.findByRole("button", { name: "Rôles et permissions" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/roles");
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<EspaceTenant />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("propose de réessayer quand le chargement de la session échoue", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_espace_1"),
      reponse(200, SESSION_COURANTE),
    );
    const user = userEvent.setup();
    render(<EspaceTenant />);

    expect(await screen.findByText("req_espace_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("École Alpha")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("se déconnecte en appelant le BFF, en purgeant les caches locaux et en revenant à la connexion", async () => {
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("autre.outil", "conserve");
    window.sessionStorage.setItem("tenant:filtre", "ancien");
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, { deconnecte: true }),
    );
    const user = userEvent.setup();
    render(<EspaceTenant />);

    await user.click(
      await screen.findByRole("button", { name: "Se déconnecter" }),
    );

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/connexion"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock.mock.calls[1]?.[0]).toBe("/api/auth/logout");
    expect((fetchMock.mock.calls[1]?.[1] as RequestInit).method).toBe("POST");
    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("conserve");
    expect(window.sessionStorage.getItem("tenant:filtre")).toBeNull();
  });
});
