import * as React from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ListeEtablissements } from "@/features/plateforme/liste-etablissements";
import { rendreEcran, simulerApi } from "../aide/ecran";

/**
 * Écran de cycle de vie des établissements (US-05-02, FR-SAAS-004,
 * FR-SAAS-005, UX-PLT-04) : liste des établissements, cherchée et paginée par
 * le serveur (US-25-01), transition motivée,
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
  return new Response(JSON.stringify(corps), { status });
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

const page = (items: unknown[], total = items.length) => ({
  items,
  page: 1,
  page_size: 25,
  total,
});

const rendre = (url = "/plateforme/etablissements") =>
  rendreEcran(<ListeEtablissements />, { url });

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
});

describe("ListeEtablissements", () => {
  it("affiche la liste et applique une suspension motivée avec sessions révoquées", async () => {
    const fetchMock = installerFetch(
      reponse(200, page([TENANT_ACTIF])),
      reponse(200, {
        tenant: TENANT_SUSPENDU,
        previous_status: "active",
        sessions_revoked: 2,
      }),
    );
    const user = userEvent.setup();
    rendre();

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
      reponse(200, page([TENANT_ACTIF])),
    );
    const user = userEvent.setup();
    rendre();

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
      reponse(200, page([TENANT_ACTIF])),
      erreurApi(409, "TENANT_STATE_INVALID"),
    );
    const user = userEvent.setup();
    rendre();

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
    const { unmount } = rendre();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Accès non autorisé",
    );
    unmount();

    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    rendre();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Votre session n'est pas valide.",
    );
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("affiche un établissement archivé sans transition possible", async () => {
    installerFetch(
      reponse(
        200,
        page([
          {
            ...TENANT_ACTIF,
            status: "archived",
            archived_at: "2026-12-23T12:00:00Z",
          },
        ]),
      ),
    );
    rendre();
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

  it.each([
    [
      { status: "pending", expires_at: "2026-12-28T10:00:00Z", owner_active: false },
      /^Invitation envoyée, valable jusqu'au 28\/12\/2026 à /,
      true,
    ],
    [
      { status: "expired", expires_at: "2026-12-20T10:00:00Z", owner_active: false },
      /^Invitation expirée le 20\/12\/2026 à /,
      true,
    ],
    [
      { status: "accepted", expires_at: "2026-12-20T10:00:00Z", owner_active: true },
      /^Invitation acceptée\.$/,
      false,
    ],
  ])("dit où en est la première invitation (%o)", async (invitation, phrase, renvoi) => {
    const first_invitation = { email: "direction@ecole-horizons.cd", ...invitation };
    installerFetch(reponse(200, page([{ ...TENANT_ACTIF, first_invitation }])));
    rendre();
    expect(await screen.findByText(phrase)).toBeInTheDocument();
    expect(screen.queryAllByText("Renvoyer l'invitation").length > 0).toBe(renvoi);
  });

  it("renvoie la première invitation à une adresse corrigée", async () => {
    const appels = simulerApi({
      "GET /api/platform/tenants": {
        corps: page([
          {
            ...TENANT_ACTIF,
            first_invitation: {
              status: "expired",
              email: "faute@ecole-horizons.cd",
              expires_at: "2026-12-20T10:00:00Z",
              owner_active: false,
            },
          },
        ]),
      },
      [`POST /platform/tenants/${TENANT_ID}/invitation`]: ({ corps }) => ({
        statut: 201,
        corps: {
          invitation: {
            id: "0195f000-0000-7000-8000-000000000110",
            tenant_id: TENANT_ID,
            email: (corps as { email: string }).email,
            role_code: "PROMOTEUR",
            expires_at: "2026-12-28T10:00:00Z",
            status: "pending",
            is_initial_admin: true,
          },
          invitation_email_sent: true,
        },
      }),
    });
    const user = userEvent.setup({ delay: null });
    rendre();
    const champ = await screen.findByLabelText(/^Adresse du premier administrateur/);
    expect(champ).toHaveValue("faute@ecole-horizons.cd");
    await user.clear(champ);
    await user.type(champ, "juste@ecole-horizons.cd");
    await user.click(
      screen.getByRole("button", {
        name: "Renvoyer l'invitation pour École Les Horizons",
      }),
    );
    expect(
      await screen.findByText("Invitation envoyée à juste@ecole-horizons.cd."),
    ).toBeInTheDocument();
    expect(screen.getByText(/^Invitation envoyée, valable jusqu'au 28\/12\/2026/)).toBeInTheDocument();
    expect(screen.queryByText(/^Invitation expirée/)).not.toBeInTheDocument();
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({ email: "juste@ecole-horizons.cd" });
  });

  it("garde la recherche à l'écran quand on efface un filtre sans résultat", async () => {
    // La liste entière n'arrive jamais : reste ce que l'écran dit en l'attendant.
    vi.stubGlobal(
      "fetch",
      vi.fn((entree: string) =>
        entree.includes("q=zzz")
          ? Promise.resolve(reponse(200, page([])))
          : new Promise(() => {}),
      ),
    );
    const user = userEvent.setup({ delay: null });
    rendre("/plateforme/etablissements?q=zzz");
    const champ = await screen.findByRole("searchbox", {
      name: "Nom, code ou domaine",
    });
    await user.click(
      await screen.findByRole("button", { name: "Effacer les filtres" }),
    );
    await waitFor(() => expect(window.location.search).toBe(""));
    expect(champ).toBeInTheDocument();
    expect(screen.queryByText(/encore enregistré/)).not.toBeInTheDocument();
  });

  it("atteint l'établissement de la page suivante et cherche sur le serveur", async () => {
    const tous = Array.from({ length: 26 }, (_, rang) => ({
      ...TENANT_ACTIF,
      id: `0195f000-0000-7000-8000-0000000002${String(rang).padStart(2, "0")}`,
      name: `École ${rang + 1}`,
    }));
    const appels = simulerApi({
      "GET /api/platform/tenants": ({ recherche }) => {
        const debut = (Number(recherche.get("page")) - 1) * 25;
        return recherche.get("q")
          ? { corps: page([TENANT_ACTIF]) }
          : { corps: page(tous.slice(debut, debut + 25), 26) };
      },
    });
    const user = userEvent.setup({ delay: null });
    rendre();

    expect(await screen.findByText("26 au total")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "École 26" })).toBeNull();
    const pages = screen.getByRole("navigation", {
      name: "Pagination des établissements",
    });
    await user.click(within(pages).getByRole("button", { name: "Suivant" }));
    expect(
      await screen.findByRole("heading", { name: "École 26" }),
    ).toBeInTheDocument();

    await user.type(
      screen.getByRole("searchbox", {
        name: "Nom, code ou domaine",
      }),
      "horizons",
    );
    expect(
      await screen.findByRole("heading", { name: "École Les Horizons" }),
    ).toBeInTheDocument();
    expect(screen.getByText("1 trouvé")).toBeInTheDocument();
    const derniere = appels.mock.calls.at(-1)![0].recherche;
    expect([derniere.get("q"), derniere.get("page")]).toEqual(["horizons", "1"]);

    await user.click(screen.getByRole("combobox", { name: "Statut" }));
    // Seulement les états où une école peut être : un filtre trouve toujours.
    expect(
      (await screen.findAllByRole("option")).map((option) => option.textContent),
    ).toEqual(["Tous", "En configuration", "Actif", "Suspendu", "Archivé"]);
    await user.click(screen.getByRole("option", { name: "Suspendu" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("status")).toBe(
        "suspended",
      ),
    );

    for (const attendu of ["name", "-name"]) {
      await user.click(screen.getByRole("button", { name: /^Tri/ }));
      await user.click(await screen.findByRole("menuitem", { name: /^Nom/ }));
      await waitFor(() =>
        expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toBe(attendu),
      );
    }
  });
});
