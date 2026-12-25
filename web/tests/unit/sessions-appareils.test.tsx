import * as React from "react";
import {
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SessionsAppareils } from "@/features/compte/sessions-appareils";
import { formatDate, formatTime } from "@/lib/format";

/**
 * Écran Sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013,
 * UX-AUTH-08) : liste des sessions actives de l'utilisateur connecté avec
 * date, appareil, agent, adresse IP et dernière activité, révocation d'une
 * session ou de toutes les autres après confirmation, session invalide
 * ramenée à la connexion, panne réessayable. Aucune donnée réelle ;
 * identifiants synthétiques.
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

const AGENT_CHROME =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0.0.0";
const AGENT_SAFARI =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/604.1";

const SESSION_1 = {
  id: "0195f000-0000-7000-8000-000000000001",
  current: true,
  device: "Chrome · Windows",
  agent: AGENT_CHROME,
  ip_address: "203.0.113.10",
  created_at: "2026-12-18T08:00:00Z",
  last_activity_at: "2026-12-19T09:30:00Z",
  expires_at: "2026-12-19T10:00:00Z",
  tenant: ALPHA,
};

const SESSION_2 = {
  id: "0195f000-0000-7000-8000-000000000002",
  current: false,
  device: "Safari · iOS",
  agent: AGENT_SAFARI,
  ip_address: "198.51.100.23",
  created_at: "2026-12-17T12:00:00Z",
  last_activity_at: "2026-12-18T20:15:00Z",
  expires_at: "2026-12-24T12:00:00Z",
  tenant: ALPHA,
};

const LISTE_DEUX = { sessions: [SESSION_1, SESSION_2] };
const LISTE_UNE = { sessions: [SESSION_1] };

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

const NOM_TABLE = "Sessions et appareils";

async function attendreTable() {
  const table = await screen.findByRole("table", { name: NOM_TABLE });
  return table;
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("SessionsAppareils", () => {
  it("affiche uniquement les sessions de l'utilisateur connecté avec date, appareil, agent et dernière activité", async () => {
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_DEUX),
    );
    render(<SessionsAppareils />);

    const table = await attendreTable();
    const dansTable = within(table);

    expect(screen.getByText(EMAIL)).toBeInTheDocument();
    expect(dansTable.getByText("Chrome · Windows")).toBeInTheDocument();
    expect(dansTable.getByText("Safari · iOS")).toBeInTheDocument();
    expect(dansTable.getByText(AGENT_CHROME)).toBeInTheDocument();
    expect(dansTable.getByText(AGENT_SAFARI)).toBeInTheDocument();
    expect(dansTable.getByText("203.0.113.10")).toBeInTheDocument();
    expect(dansTable.getByText("198.51.100.23")).toBeInTheDocument();
    expect(dansTable.getAllByText("École Alpha")).toHaveLength(2);
    // La date de création de SESSION_1 et la dernière activité de SESSION_2
    // tombent le même jour calendaire à Kinshasa : deux occurrences.
    expect(
      dansTable.getAllByText(formatDate(SESSION_1.created_at)),
    ).toHaveLength(2);
    expect(
      dansTable.getByText(formatTime(SESSION_1.created_at)),
    ).toBeInTheDocument();
    expect(
      dansTable.getAllByText(formatDate(SESSION_2.last_activity_at)),
    ).toHaveLength(2);
    expect(
      dansTable.getByText(formatTime(SESSION_2.last_activity_at)),
    ).toBeInTheDocument();

    // Badge de session actuelle et bouton de révocation sur les seules
    // sessions qui ne sont pas la session courante.
    expect(dansTable.getAllByText("Session actuelle")).toHaveLength(1);
    expect(
      dansTable.getAllByRole("button", { name: "Révoquer" }),
    ).toHaveLength(1);

    // Une ligne d'en-tête et deux lignes de session : aucune session tierce.
    expect(dansTable.getAllByRole("row")).toHaveLength(3);

    // La liste passée par le BFF n'est jamais filtrée côté client sur un
    // identifiant d'utilisateur fourni par l'écran.
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/session");
    expect(fetchMock.mock.calls[1]?.[0]).toBe("/api/auth/sessions");
    const initListe = fetchMock.mock.calls[1]?.[1] as RequestInit;
    expect(initListe.method).toBe("GET");
    expect(initListe.credentials).toBe("same-origin");
    expect(initListe.body).toBeUndefined();
  });

  it("révoque une session après confirmation puis recharge la liste", async () => {
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_DEUX),
      reponse(204, null),
      reponse(200, LISTE_UNE),
    );
    const user = userEvent.setup();
    render(<SessionsAppareils />);

    const table = await attendreTable();
    await user.click(
      within(table).getByRole("button", { name: "Révoquer" }),
    );

    const dialogue = await screen.findByRole("alertdialog");
    expect(
      within(dialogue).getByText("Révoquer cette session"),
    ).toBeInTheDocument();
    expect(within(dialogue).getByText(/Safari · iOS/)).toBeInTheDocument();

    await user.click(
      within(dialogue).getByRole("button", { name: "Révoquer la session" }),
    );

    expect(
      await screen.findByText(
        "Session révoquée. L'appareil devra se reconnecter.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(4));
    expect(fetchMock.mock.calls[2]?.[0]).toBe("/api/auth/sessions/revoke");
    const initRevocation = fetchMock.mock.calls[2]?.[1] as RequestInit;
    expect(initRevocation.method).toBe("POST");
    expect(JSON.parse(String(initRevocation.body))).toEqual({
      session_id: SESSION_2.id,
    });
    expect(fetchMock.mock.calls[3]?.[0]).toBe("/api/auth/sessions");

    await waitFor(() => {
      const dansTable = within(screen.getByRole("table", { name: NOM_TABLE }));
      expect(dansTable.getAllByRole("row")).toHaveLength(2);
      expect(dansTable.queryByText("Safari · iOS")).not.toBeInTheDocument();
    });
    expect(
      screen.getByRole("button", { name: "Révoquer toutes les autres sessions" }),
    ).toBeDisabled();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("révoque toutes les autres sessions après confirmation et annonce le nombre", async () => {
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_DEUX),
      reponse(200, { revoked_count: 1 }),
      reponse(200, LISTE_UNE),
    );
    const user = userEvent.setup();
    render(<SessionsAppareils />);

    await attendreTable();
    await user.click(
      screen.getByRole("button", {
        name: "Révoquer toutes les autres sessions",
      }),
    );

    const dialogue = await screen.findByRole("alertdialog");
    expect(
      within(dialogue).getByText("Révoquer toutes les autres sessions"),
    ).toBeInTheDocument();
    expect(
      within(dialogue).getByText(/Votre session actuelle reste active\./),
    ).toBeInTheDocument();

    await user.click(
      within(dialogue).getByRole("button", {
        name: "Révoquer les autres sessions",
      }),
    );

    expect(
      await screen.findByText(
        "1 session révoquée. L'appareil devra se reconnecter.",
      ),
    ).toBeInTheDocument();

    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(4));
    expect(fetchMock.mock.calls[2]?.[0]).toBe("/api/auth/sessions/revoke-others");
    expect((fetchMock.mock.calls[2]?.[1] as RequestInit).method).toBe("POST");
    expect(fetchMock.mock.calls[3]?.[0]).toBe("/api/auth/sessions");

    await waitFor(() => {
      const dansTable = within(screen.getByRole("table", { name: NOM_TABLE }));
      expect(dansTable.getAllByRole("row")).toHaveLength(2);
      expect(dansTable.queryByText("Safari · iOS")).not.toBeInTheDocument();
    });
  });

  it("garde le dialogue ouvert avec un message générique quand la révocation échoue", async () => {
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_DEUX),
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_revocation_1"),
    );
    const user = userEvent.setup();
    render(<SessionsAppareils />);

    const table = await attendreTable();
    await user.click(
      within(table).getByRole("button", { name: "Révoquer" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(
      within(dialogue).getByRole("button", { name: "Révoquer la session" }),
    );

    expect(
      await within(dialogue).findByText(/La révocation n'a pas pu aboutir/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(3);

    // Le dialogue reste fermable et la liste n'est pas modifiée.
    await user.click(within(dialogue).getByRole("button", { name: "Annuler" }));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    const dansTable = within(screen.getByRole("table", { name: NOM_TABLE }));
    expect(dansTable.getAllByRole("row")).toHaveLength(3);
  });

  it("désactive la révocation globale quand aucune autre session n'est active", async () => {
    installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_UNE),
    );
    render(<SessionsAppareils />);

    const table = await attendreTable();
    expect(
      screen.getByRole("button", {
        name: "Révoquer toutes les autres sessions",
      }),
    ).toBeDisabled();
    expect(
      within(table).queryByRole("button", { name: "Révoquer" }),
    ).not.toBeInTheDocument();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<SessionsAppareils />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("traite une liste refusée en session invalide", async () => {
    installerFetch(
      reponse(200, SESSION_COURANTE),
      erreurApi(401, "SESSION_INVALID"),
    );
    render(<SessionsAppareils />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
  });

  it("propose de réessayer quand le chargement des sessions échoue", async () => {
    const fetchMock = installerFetch(
      reponse(200, SESSION_COURANTE),
      erreurApi(503, "SERVICE_UNAVAILABLE", "req_sessions_1"),
      reponse(200, SESSION_COURANTE),
      reponse(200, LISTE_DEUX),
    );
    const user = userEvent.setup();
    render(<SessionsAppareils />);

    expect(await screen.findByText("req_sessions_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await attendreTable()).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(4);
  });

  it("montre l'appareil actuel en premier, quel que soit l'ordre reçu", async () => {
    installerFetch(
      reponse(200, SESSION_COURANTE),
      reponse(200, { sessions: [SESSION_2, SESSION_1] }),
    );
    render(<SessionsAppareils />);

    const lignes = within(await attendreTable()).getAllByRole("row");
    expect(lignes[1]?.textContent).toContain("Session actuelle");
    expect(lignes[2]?.textContent).toContain("Safari · iOS");
  });
});
