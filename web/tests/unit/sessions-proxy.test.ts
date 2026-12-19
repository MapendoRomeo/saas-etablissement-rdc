import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as sessionsGET } from "@/app/api/auth/sessions/route";
import { POST as revokePOST } from "@/app/api/auth/sessions/revoke/route";
import { POST as revokeOthersPOST } from "@/app/api/auth/sessions/revoke-others/route";

/**
 * Relais BFF des sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013,
 * UX-AUTH-08) : liste assainie de l'utilisateur connecté, révocation d'une
 * session, révocation des autres sessions, en-tête `Authorization: Bearer`
 * issu du cookie `HttpOnly`, refus sans cookie, purge sur `401` de l'API et
 * traduction générique des pannes amont.
 */

function requete(
  url: string,
  options: { method?: string; corps?: string; cookie?: string } = {},
): Request {
  const headers: Record<string, string> = {};
  if (options.corps !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  if (options.cookie) {
    headers.Cookie = options.cookie;
  }
  return new Request(`http://localhost:3000${url}`, {
    method: options.method ?? "GET",
    headers,
    body: options.corps,
  });
}

function reponseApi(status: number, texte: string): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(),
    text: async () => texte,
  } as Response;
}

const ALPHA = {
  membership_id: "m-1",
  tenant_id: "t-1",
  tenant_name: "École Alpha",
};

const SESSION_COURANTE = {
  id: "0195f000-0000-7000-8000-000000000001",
  current: true,
  device: "Chrome · Windows",
  agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0",
  ip_address: "203.0.113.10",
  created_at: "2026-12-18T08:00:00Z",
  last_activity_at: "2026-12-19T09:30:00Z",
  expires_at: "2026-12-19T10:00:00Z",
  tenant: ALPHA,
};

const SESSION_AUTRE = {
  id: "0195f000-0000-7000-8000-000000000002",
  current: false,
  device: "Safari · iOS",
  agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/604.1",
  ip_address: "198.51.100.23",
  created_at: "2026-12-17T12:00:00Z",
  last_activity_at: "2026-12-18T20:15:00Z",
  expires_at: "2026-12-24T12:00:00Z",
  tenant: ALPHA,
};

const CORPS_ERREUR_SESSION = JSON.stringify({
  code: "SESSION_INVALID",
  message: "Votre session n'est pas valide. Connectez-vous à nouveau.",
  details: [],
  request_id: null,
  trace_id: null,
});

const COOKIE_ACCES = "saas_access=jeton-acces-cookie";

function verifierPurge(cookies: string[]) {
  expect(cookies).toHaveLength(2);
  expect(
    cookies.some((cookie) => cookie.startsWith("saas_access=;")),
  ).toBe(true);
  expect(
    cookies.some(
      (cookie) =>
        cookie.startsWith("saas_refresh=;") && cookie.includes("Max-Age=0"),
    ),
  ).toBe(true);
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — liste des sessions et appareils", () => {
  const ROUTE = "/api/auth/sessions";

  it("relaie la liste assainie avec le jeton d'accès en en-tête", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          sessions: [
            { ...SESSION_COURANTE, refresh_token_hash: "ne-doit-pas-fuiter" },
            SESSION_AUTRE,
          ],
          total: 2,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionsGET(
      requete(ROUTE, {
        cookie: `autre=1; ${COOKIE_ACCES}; theme=clair`,
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({ sessions: [SESSION_COURANTE, SESSION_AUTRE] });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("ne-doit-pas-fuiter");
    expect(texte).not.toContain("total");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/sessions");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes.Accept).toBe("application/json");
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionsGET(requete(ROUTE));

    expect(reponse.status).toBe(401);
    const corps = await reponse.json();
    expect(corps.code).toBe("SESSION_INVALID");
    expect(corps.message).toBe(
      "Votre session n'est pas valide. Connectez-vous à nouveau.",
    );
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const reponse = await sessionsGET(
      requete(ROUTE, { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("traduit une panne amont en 503 générique sans fuite du corps brut", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          reponseApi(500, "panique interne: connection pool exhausted"),
        ),
    );

    const reponse = await sessionsGET(
      requete(ROUTE, { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(
      "Le service des sessions est momentanément indisponible.",
    );
    expect(JSON.stringify(corps)).not.toContain("connection pool");
  });

  it("traduit une API injoignable en 503 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await sessionsGET(
      requete(ROUTE, { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(503);
    expect((await reponse.json()).code).toBe("SERVICE_UNAVAILABLE");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("rejette une liste inexploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          200,
          JSON.stringify({
            sessions: [{ id: SESSION_COURANTE.id, current: true }],
          }),
        ),
      ),
    );

    const reponse = await sessionsGET(
      requete(ROUTE, { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
  });
});

describe("BFF — révocation d'une session", () => {
  const ROUTE = "/api/auth/sessions/revoke";

  it("relaie DELETE avec le jeton d'accès et renvoie 204 en succès", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(204, ""));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ session_id: SESSION_AUTRE.id }),
      }),
    );

    expect(reponse.status).toBe(204);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.getSetCookie()).toEqual([]);

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(
      `http://backend.test/api/v1/auth/sessions/${SESSION_AUTRE.id}`,
    );
    expect(init.method).toBe("DELETE");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(init.body).toBeUndefined();
  });

  it("refuse un corps invalide sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponseJson = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: "pas-json",
      }),
    );
    expect(reponseJson.status).toBe(400);
    expect((await reponseJson.json()).code).toBe("VALIDATION_ERROR");

    const reponseSansId = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ session_id: "   " }),
      }),
    );
    expect(reponseSansId.status).toBe(422);
    const corps = await reponseSansId.json();
    expect(corps.code).toBe("VALIDATION_ERROR");
    expect(corps.details).toEqual([
      "session_id : L'identifiant de session est obligatoire.",
    ]);

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ session_id: SESSION_AUTRE.id }),
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const reponse = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ session_id: SESSION_AUTRE.id }),
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("relaie une erreur métier de l'API (404 SESSION_NOT_FOUND)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsApi = JSON.stringify({
      code: "SESSION_NOT_FOUND",
      message: "La session demandée est introuvable.",
      details: [],
      request_id: null,
      trace_id: null,
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(404, corpsApi)),
    );

    const reponse = await revokePOST(
      requete(ROUTE, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ session_id: "id-inconnu" }),
      }),
    );

    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("SESSION_NOT_FOUND");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });
});

describe("BFF — révocation de toutes les autres sessions", () => {
  const ROUTE = "/api/auth/sessions/revoke-others";

  it("relaie la révocation et ne renvoie que le compteur assaini", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({ revoked_count: 2, sessions_revoquees: ["x", "y"] }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await revokeOthersPOST(
      requete(ROUTE, { method: "POST", cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual({ revoked_count: 2 });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/sessions/revoke-others");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await revokeOthersPOST(
      requete(ROUTE, { method: "POST" }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const reponse = await revokeOthersPOST(
      requete(ROUTE, { method: "POST", cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("rejette un compteur inexploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          reponseApi(200, JSON.stringify({ revoked_count: "deux" })),
        ),
    );

    const reponse = await revokeOthersPOST(
      requete(ROUTE, { method: "POST", cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
  });
});
