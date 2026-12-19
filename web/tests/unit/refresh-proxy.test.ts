import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as refreshPOST } from "@/app/api/auth/refresh/route";
import { GET as sessionGET } from "@/app/api/auth/session/route";

/**
 * Relais BFF de rafraîchissement rotatif et rafraîchissement transparent de
 * la session courante (US-02-05, FR-AUTH-002, FR-AUTH-009) : rotation des
 * cookies `HttpOnly`, retrait des jetons du corps, purge des cookies sur refus
 * de l'API, conservation des cookies en cas d'indisponibilité, et pose des
 * jetons rotatifs même si la relecture de session échoue ensuite.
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

const BETA = {
  membership_id: "m-2",
  tenant_id: "t-2",
  tenant_name: "École Bêta",
};

const CORPS_RAFRAICHISSEMENT = JSON.stringify({
  selection_required: false,
  access_token: "jeton-acces-rotatif-2",
  refresh_token: "b".repeat(64),
  token_type: "Bearer",
  expires_in: 900,
  refresh_expires_in: 2591000,
  user_id: "u-1",
  email: "directeur@ecole.rdc",
  tenant: ALPHA,
  memberships: [ALPHA, BETA],
});

const CORPS_SESSION = JSON.stringify({
  user_id: "u-1",
  email: "directeur@ecole.rdc",
  tenant: ALPHA,
  memberships: [ALPHA, BETA],
  access_token: "jeton-qui-ne-doit-pas-fuiter",
  champ_intrus: "ignore",
});

const CORPS_ERREUR_SESSION = JSON.stringify({
  code: "SESSION_INVALID",
  message: "Votre session n'est pas valide. Connectez-vous à nouveau.",
  details: [],
  request_id: null,
  trace_id: null,
});

function verifierPurge(cookies: string[]) {
  expect(cookies).toHaveLength(2);
  const cookieAcces = cookies.find((cookie) =>
    cookie.startsWith("saas_access=;"),
  );
  const cookieRafraichissement = cookies.find((cookie) =>
    cookie.startsWith("saas_refresh=;"),
  );
  expect(cookieAcces).toContain("Path=/;");
  expect(cookieAcces).toContain("Max-Age=0");
  expect(cookieAcces).toContain("HttpOnly");
  expect(cookieAcces).toContain("SameSite=Lax");
  expect(cookieRafraichissement).toContain("Path=/api/auth;");
  expect(cookieRafraichissement).toContain("Max-Age=0");
  expect(cookieRafraichissement).toContain("HttpOnly");
  expect(cookieRafraichissement).toContain("SameSite=Lax");
}

function verifierRotation(cookies: string[]) {
  expect(cookies).toHaveLength(2);
  const cookieAcces = cookies.find((cookie) =>
    cookie.startsWith("saas_access=jeton-acces-rotatif-2;"),
  );
  const cookieRafraichissement = cookies.find((cookie) =>
    cookie.startsWith(`saas_refresh=${"b".repeat(64)};`),
  );
  expect(cookieAcces).toContain("Path=/;");
  expect(cookieAcces).toContain("Max-Age=900");
  expect(cookieAcces).toContain("HttpOnly");
  expect(cookieAcces).toContain("SameSite=Lax");
  expect(cookieRafraichissement).toContain("Path=/api/auth;");
  expect(cookieRafraichissement).toContain("Max-Age=2591000");
  expect(cookieRafraichissement).toContain("HttpOnly");
  expect(cookieRafraichissement).toContain("SameSite=Lax");
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — rafraîchissement rotatif", () => {
  const ROUTE = "/api/auth/refresh";

  it("fait tourner les cookies et retire les jetons du corps", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(200, CORPS_RAFRAICHISSEMENT));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await refreshPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: `autre=1; saas_refresh=${"a".repeat(64)}; theme=clair`,
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      selection_required: false,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
      tenant: ALPHA,
      memberships: [ALPHA, BETA],
    });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("jeton-acces-rotatif-2");
    expect(texte).not.toContain("b".repeat(64));
    verifierRotation(reponse.headers.getSetCookie());

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/refresh");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBeUndefined();
    expect(JSON.parse(String(init.body))).toEqual({
      refresh_token: "a".repeat(64),
    });
  });

  it("refuse sans cookie de rafraîchissement sans appeler l'API et purge les cookies", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await refreshPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );

    expect(reponse.status).toBe(401);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps.code).toBe("SESSION_INVALID");
    expect(corps.message).toBe(
      "Votre session n'est pas valide. Connectez-vous à nouveau.",
    );
    verifierPurge(reponse.headers.getSetCookie());
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API refuse le rafraîchissement (401)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const reponse = await refreshPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: `saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(401);
    const corps = await reponse.json();
    expect(corps.code).toBe("SESSION_INVALID");
    expect(corps.details).toEqual([]);
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("conserve les cookies quand l'API est injoignable (503 générique)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await refreshPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: `saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(JSON.stringify(corps)).not.toContain("ECONNREFUSED");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("force la reconnexion si la réponse de rafraîchissement est inexploitable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          200,
          JSON.stringify({ user_id: "u-1", email: "directeur@ecole.rdc" }),
        ),
      ),
    );

    const reponse = await refreshPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: `saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });
});

describe("BFF — rafraîchissement transparent de la session courante", () => {
  const ROUTE = "/api/auth/session";

  it("rafraîchit puis relit la session quand le cookie d'accès a expiré", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(200, CORPS_RAFRAICHISSEMENT))
      .mockResolvedValueOnce(reponseApi(200, CORPS_SESSION));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, { cookie: `saas_refresh=${"a".repeat(64)}` }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      user_id: "u-1",
      email: "directeur@ecole.rdc",
      tenant: ALPHA,
      memberships: [ALPHA, BETA],
    });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("jeton-acces-rotatif-2");
    expect(texte).not.toContain("jeton-qui-ne-doit-pas-fuiter");
    expect(texte).not.toContain("champ_intrus");
    verifierRotation(reponse.headers.getSetCookie());

    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [urlRafraichissement, initRafraichissement] = fetchMock.mock
      .calls[0] as [string, RequestInit];
    expect(urlRafraichissement).toBe("http://backend.test/api/v1/auth/refresh");
    expect(initRafraichissement.method).toBe("POST");
    expect(JSON.parse(String(initRafraichissement.body))).toEqual({
      refresh_token: "a".repeat(64),
    });
    const [urlSession, initSession] = fetchMock.mock.calls[1] as [
      string,
      RequestInit,
    ];
    expect(urlSession).toBe("http://backend.test/api/v1/auth/session");
    expect(initSession.method).toBe("GET");
    const entetes = initSession.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-rotatif-2");
  });

  it("rafraîchit quand l'API rejette le jeton d'accès par un 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(401, CORPS_ERREUR_SESSION))
      .mockResolvedValueOnce(reponseApi(200, CORPS_RAFRAICHISSEMENT))
      .mockResolvedValueOnce(reponseApi(200, CORPS_SESSION));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, {
        cookie: `saas_access=jeton-acces-perime; saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps.tenant).toEqual(ALPHA);
    verifierRotation(reponse.headers.getSetCookie());

    expect(fetchMock).toHaveBeenCalledTimes(3);
    const [urlSession1, initSession1] = fetchMock.mock.calls[0] as [
      string,
      RequestInit,
    ];
    expect(urlSession1).toBe("http://backend.test/api/v1/auth/session");
    expect((initSession1.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-perime",
    );
    const [urlRafraichissement] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(urlRafraichissement).toBe("http://backend.test/api/v1/auth/refresh");
    const [urlSession2, initSession2] = fetchMock.mock.calls[2] as [
      string,
      RequestInit,
    ];
    expect(urlSession2).toBe("http://backend.test/api/v1/auth/session");
    expect((initSession2.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-rotatif-2",
    );
  });

  it("renvoie 401 et purge les cookies quand le rafraîchissement est refusé", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(401, CORPS_ERREUR_SESSION))
      .mockResolvedValueOnce(reponseApi(401, CORPS_ERREUR_SESSION));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, {
        cookie: `saas_access=jeton-acces-perime; saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(401);
    const corps = await reponse.json();
    expect(corps.code).toBe("SESSION_INVALID");
    expect(corps.details).toEqual([]);
    verifierPurge(reponse.headers.getSetCookie());
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("pose quand même les cookies rotatifs si la relecture de session échoue après rotation", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(401, CORPS_ERREUR_SESSION))
      .mockResolvedValueOnce(reponseApi(200, CORPS_RAFRAICHISSEMENT))
      .mockRejectedValueOnce(new Error("ECONNREFUSED"));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, {
        cookie: `saas_access=jeton-acces-perime; saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(503);
    expect((await reponse.json()).code).toBe("SERVICE_UNAVAILABLE");
    verifierRotation(reponse.headers.getSetCookie());
  });

  it("conserve les cookies sans purge quand l'API est injoignable pendant le rafraîchissement", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(401, CORPS_ERREUR_SESSION))
      .mockRejectedValueOnce(new Error("ECONNREFUSED"));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, {
        cookie: `saas_access=jeton-acces-perime; saas_refresh=${"a".repeat(64)}`,
      }),
    );

    expect(reponse.status).toBe(503);
    expect((await reponse.json()).code).toBe("SERVICE_UNAVAILABLE");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });
});
