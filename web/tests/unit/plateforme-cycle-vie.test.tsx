import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ListeEtablissements } from "@/features/plateforme/liste-etablissements";

/**
 * Écran de cycle de vie des établissements (US-05-02, FR-SAAS-004,
 * FR-SAAS-005, UX-PLT-04) : liste des établissements, transition motivée,
 * validation locale du motif, révocation des sessions affichée, erreurs
 * métier traduites sans message brut serveur, accès refusé et session
 * expirée. Aucune donnée réelle.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const TENANT_ID = "0195f000-0000-7000-8000-000000000100";

const TENANT_ACTIF = {
  id: TENANT_ID,
  code: "ecole-horizons-123456789abc",
  name: "École Les Horizons",
  status: "active",
  establishment_type: "mixte",
  country: "CD",
  domain: "ecole-horizons.cd",
  activated_at: "2026-12-01T10:00:00Z",
  suspended_at: null,
  archived_at: null,
  created_at: "2026-11-20T09:00:00Z",
  updated_at: "2026-12-01T10:00:00Z",
};

const TENANT_SUSPENDU = {
  ...TENANT_ACTIF,
  status: "suspended",
  suspended_at: "2026-12-23T12:00:00Z",
  updated_at: "2026-12-23T12:00:00Z",
};

function reponse(status: number, corps: unknown): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(),
    json: async () => corps,
  } as Response;
}

function erreurApi(status: number, code: string): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details: [],
    request_id: null,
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

describe("ListeEtablissements", () => {
  it("affiche la liste et applique une suspension motivée avec sessions révoquées", async () => {
    const fetchMock = installerFetch(
      reponse(200, { tenants: [TENANT_ACTIF] }),
      reponse(200, {
        tenant: TENANT_SUSPENDU,
        previous_status: "active",
        sessions_revoked: 2,
      }),
    );
    const user = userEvent.setup();
    render(<ListeEtablissements />);

    expect(
      await screen.findByRole("heading", { name: "École Les Horizons" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Actif")).toBeInTheDocument();

    await user.type(
      screen.getByLabelText(/^Motif du changement d'état/),
      "  Suspension pour impayés  ",
    );
    await user.click(
      screen.getByRole("button", { name: "Appliquer la transition" }),
    );

    const message = await screen.findByRole("status");
    expect(message).toHaveTextContent("Établissement suspendu");
    expect(message).toHaveTextContent("Suspendu");
    expect(message).toHaveTextContent("2 session(s) active(s) révoquée(s)");
    expect(screen.queryByText("Message serveur brut")).not.toBeInTheDocument();

    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(url).toBe(`/api/platform/tenants/${TENANT_ID}/suspend`);
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      reason: "Suspension pour impayés",
    });
    expect(
      screen.getByLabelText(/^Transition pour École Les Horizons/),
    ).toHaveValue("reactivate");
  });

  it("valide le motif localement avant tout appel réseau", async () => {
    const fetchMock = installerFetch(
      reponse(200, { tenants: [TENANT_ACTIF] }),
    );
    const user = userEvent.setup();
    render(<ListeEtablissements />);

    await screen.findByRole("heading", { name: "École Les Horizons" });
    await user.type(
      screen.getByLabelText(/^Motif du changement d'état/),
      "abc",
    );
    await user.click(
      screen.getByRole("button", { name: "Appliquer la transition" }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "entre 5 et 500 caractères",
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("traduit un refus métier sans afficher le message brut du serveur", async () => {
    installerFetch(
      reponse(200, { tenants: [TENANT_ACTIF] }),
      erreurApi(409, "TENANT_STATE_INVALID"),
    );
    const user = userEvent.setup();
    render(<ListeEtablissements />);

    await screen.findByRole("heading", { name: "École Les Horizons" });
    await user.type(
      screen.getByLabelText(/^Motif du changement d'état/),
      "Motif valide pour le test",
    );
    await user.click(
      screen.getByRole("button", { name: "Appliquer la transition" }),
    );

    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent(
      "Cet établissement ne peut pas passer à cet état depuis son état actuel.",
    );
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("gère l'accès refusé et la session expirée", async () => {
    installerFetch(erreurApi(403, "FORBIDDEN"));
    const { unmount } = render(<ListeEtablissements />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Accès non autorisé",
    );
    unmount();

    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<ListeEtablissements />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Votre session n'est pas valide.",
    );
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("affiche un établissement archivé sans transition possible", async () => {
    installerFetch(
      reponse(200, {
        tenants: [
          {
            ...TENANT_ACTIF,
            status: "archived",
            archived_at: "2026-12-23T12:00:00Z",
          },
        ],
      }),
    );
    render(<ListeEtablissements />);
    expect(
      await screen.findByRole("heading", { name: "École Les Horizons" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Archivé")).toBeInTheDocument();
    expect(
      screen.getByText(/les écritures sont interdites/),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Appliquer la transition" }),
    ).not.toBeInTheDocument();
  });
});
