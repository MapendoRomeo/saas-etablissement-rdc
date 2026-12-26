import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EtablissementSelector } from "@/features/auth/etablissement-selector";

/**
 * Choix et bascule d'établissement (US-02-04, UX-AUTH-02) : cartes pleine
 * largeur, échange du ticket de sélection court, refus des tenants non
 * autorisés, confirmation explicite pour la bascule, purge des caches locaux
 * avant rechargement et déconnexion. Aucune donnée réelle ; identifiants
 * synthétiques.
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

const BETA = {
  membership_id: "m-2",
  tenant_id: "t-2",
  tenant_name: "École Bêta",
};

const SESSION_BETA = {
  selection_required: false,
  user_id: "u-1",
  email: EMAIL,
  tenant: BETA,
  memberships: [ALPHA, BETA],
};

const SESSION_COURANTE = {
  user_id: "u-1",
  email: EMAIL,
  tenant: ALPHA,
  memberships: [ALPHA, BETA],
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

function installerSelection(expireDansMs = 60_000) {
  window.sessionStorage.setItem(
    "saas.selection",
    JSON.stringify({
      selection_ticket: "ticket-selection-test",
      expire_le: Date.now() + expireDansMs,
      user_id: "u-1",
      email: EMAIL,
      memberships: [ALPHA, BETA],
    }),
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("EtablissementSelector — sélection initiale (plusieurs appartenances)", () => {
  it("ouvre l'espace de l'établissement choisi avec le ticket puis purge les caches locaux", async () => {
    installerSelection();
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("tenant:cache", "ancien-tenant");
    window.localStorage.setItem("autre.outil", "conserve");
    const fetchMock = installerFetch(reponse(200, SESSION_BETA));
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    expect(await screen.findByText("École Alpha")).toBeInTheDocument();
    expect(screen.getByText("École Bêta")).toBeInTheDocument();
    expect(screen.getByText(EMAIL)).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: /École Bêta/ }));

    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/espace"));
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/auth/select-tenant");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      tenant_id: "t-2",
      selection_ticket: "ticket-selection-test",
    });
    expect(String(init.cache)).toBe("no-store");

    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("tenant:cache")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("conserve");
    expect(window.sessionStorage.getItem("saas.selection")).toBeNull();
  });

  it("refuse un établissement non autorisé sans quitter l'écran de sélection", async () => {
    installerSelection();
    installerFetch(erreurApi(403, "TENANT_NOT_AUTHORIZED"));
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    await user.click(
      await screen.findByRole("button", { name: /École Bêta/ }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Vous n'êtes pas autorisé à accéder à cet établissement.",
    );
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();
    expect(window.sessionStorage.getItem("saas.selection")).not.toBeNull();
    expect(screen.getByRole("button", { name: /École Alpha/ })).toBeEnabled();
  });

  it("ramène à la connexion quand le ticket de sélection est expiré ou invalide", async () => {
    installerSelection();
    installerFetch(erreurApi(401, "SELECTION_TICKET_INVALID"));
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    await user.click(
      await screen.findByRole("button", { name: /École Alpha/ }),
    );

    expect(
      await screen.findByText("Votre sélection a expiré."),
    ).toBeInTheDocument();
    expect(window.sessionStorage.getItem("saas.selection")).toBeNull();

    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("propose de réessayer après une panne réseau lors du choix", async () => {
    installerSelection();
    const fetchMock = installerFetch(
      new Error("hors ligne"),
      reponse(200, SESSION_BETA),
    );
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    await user.click(
      await screen.findByRole("button", { name: /École Bêta/ }),
    );

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/espace"));
    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({
      tenant_id: "t-2",
      selection_ticket: "ticket-selection-test",
    });
  });
});

describe("EtablissementSelector — ce que chaque école dit d'elle (UX-AUTH-02)", () => {
  it("montre le rôle et la dernière ouverture, et propose la dernière école ouverte", async () => {
    installerSelection();
    const brut = JSON.parse(
      window.sessionStorage.getItem("saas.selection") ?? "{}",
    ) as { memberships: unknown[] };
    brut.memberships = [
      {
        ...BETA,
        roles: ["Directeur", "Enseignant"],
        last_opened_at: "2026-12-18T09:00:00Z",
      },
      { ...ALPHA, roles: [], is_owner: true },
    ];
    window.sessionStorage.setItem("saas.selection", JSON.stringify(brut));
    render(<EtablissementSelector />);
    const [premiere, seconde] = await screen.findAllByRole("button", {
      name: /École/,
    });
    expect(premiere).toHaveTextContent("École Bêta");
    expect(premiere).toHaveTextContent("Directeur, Enseignant");
    expect(premiere).toHaveTextContent(
      "Votre dernière école, ouverte le 18/12/2026",
    );
    // Entrée suffit pour y revenir.
    expect(premiere).toHaveFocus();
    expect(seconde).toHaveTextContent("Propriétaire");
    expect(seconde).toHaveTextContent("Choisir cet établissement");
  });

  it("ne propose aucune école à qui n'en a encore ouvert aucune", async () => {
    installerSelection();
    render(<EtablissementSelector />);
    const cartes = await screen.findAllByRole("button", { name: /École/ });
    for (const carte of cartes) expect(carte).not.toHaveFocus();
    expect(screen.queryByText(/Votre dernière école/)).not.toBeInTheDocument();
  });
});

describe("EtablissementSelector — bascule depuis une session ouverte", () => {
  it("exige une confirmation explicite puis bascule et purge les caches locaux", async () => {
    // La sélection expirée est ignorée : l'écran retombe sur la session.
    installerSelection(-1_000);
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("autre.outil", "conserve");
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, SESSION_BETA),
    );
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    const carteAlpha = await screen.findByRole("button", {
      name: /École Alpha/,
    });
    expect(carteAlpha).toBeDisabled();
    expect(carteAlpha).toHaveAttribute("aria-current", "true");
    expect(screen.getByText("Établissement actuel")).toBeInTheDocument();
    expect(window.sessionStorage.getItem("saas.selection")).toBeNull();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/session");

    await user.click(screen.getByRole("button", { name: /École Bêta/ }));
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Changer d'établissement ?",
    });
    expect(dialogue).toHaveTextContent("École Alpha");
    expect(dialogue).toHaveTextContent("École Bêta");
    // La bascule n'est pas partie sans confirmation.
    expect(fetchMock).toHaveBeenCalledTimes(1);

    await user.click(
      within(dialogue).getByRole("button", {
        name: "Changer d'établissement",
      }),
    );

    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/espace"));
    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(url).toBe("/api/auth/select-tenant");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({ tenant_id: "t-2" });
    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("conserve");
  });

  it("annule le changement d'établissement sans appeler l'API", async () => {
    const fetchMock = installerFetch(reponse(200, SESSION_COURANTE));
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    await user.click(
      await screen.findByRole("button", { name: /École Bêta/ }),
    );
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Changer d'établissement ?",
    });
    await user.click(within(dialogue).getByRole("button", { name: "Annuler" }));

    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("refuse une bascule vers un établissement non autorisé et garde la session courante", async () => {
    installerFetch(
      reponse(200, SESSION_COURANTE),
      erreurApi(403, "TENANT_NOT_AUTHORIZED"),
    );
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    await user.click(
      await screen.findByRole("button", { name: /École Bêta/ }),
    );
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Changer d'établissement ?",
    });
    await user.click(
      within(dialogue).getByRole("button", {
        name: "Changer d'établissement",
      }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Vous n'êtes pas autorisé à accéder à cet établissement.",
    );
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(naviguerMock).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: /École Alpha/ }),
    ).toHaveAttribute("aria-current", "true");
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("se déconnecte en appelant le BFF, en purgeant les caches locaux et en revenant à la connexion", async () => {
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("autre.outil", "conserve");
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, { deconnecte: true }),
    );
    const user = userEvent.setup();
    render(<EtablissementSelector />);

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
  });

  it("propose de réessayer quand le chargement de la session échoue", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_session_1"),
      reponse(200, SESSION_COURANTE),
    );
    const user = userEvent.setup();
    render(<EtablissementSelector />);

    expect(await screen.findByText("req_session_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByRole("button", { name: /École Alpha/ }),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
