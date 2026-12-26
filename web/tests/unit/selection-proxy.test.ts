import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as selectionPOST } from "@/app/api/auth/select-tenant/route";
import { GET as sessionGET } from "@/app/api/auth/session/route";
import { POST as logoutPOST } from "@/app/api/auth/logout/route";
import { reinitialiserRafraichissements } from "@/lib/auth/rafraichissement";

/**
 * Relais BFF de sélection / bascule d'établissement, de session courante et
 * de déconnexion (US-02-04, UX-AUTH-02) : décision select vs switch selon le
 * ticket de sélection, jeton `Bearer` transmis uniquement côté serveur, cookies
 * `HttpOnly` de session et de purge, erreurs génériques sans fuite.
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

function corpsSessionOuverte(tenant: typeof ALPHA, memberships: typeof ALPHA[]) {
  return JSON.stringify({
    selection_required: false,
    access_token: "jeton-acces-nouveau",
    refresh_token: "jeton-rafraichissement-nouveau",
    token_type: "Bearer",
    expires_in: 900,
    refresh_expires_in: 2592000,
    user_id: "u-1",
    email: "directeur@ecole.rdc",
    tenant,
    memberships,
  });
}

/** Réponse de l'API à une prolongation : l'accès du navigateur a expiré. */
const PROLONGATION = JSON.stringify({
  access_token: "acces-prolonge",
  refresh_token: "rafraichissement-prolonge",
  expires_in: 900,
  refresh_expires_in: 2592000,
});

function appelsApi(fetchMock: ReturnType<typeof vi.fn>): [string, string?][] {
  return (fetchMock.mock.calls as [string, RequestInit][]).map(
    ([url, init]) => [
      url.replace("http://backend.test/api/v1/auth/", ""),
      (init.headers as Record<string, string>).Authorization,
    ],
  );
}

afterEach(() => {
  reinitialiserRafraichissements();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — sélection / bascule d'établissement", () => {
  const ROUTE = "/api/auth/select-tenant";

  it("relaie le ticket de sélection vers select-tenant, pose les cookies et retire les jetons", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        reponseApi(200, corpsSessionOuverte(BETA, [ALPHA, BETA])),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          tenant_id: "t-2",
          selection_ticket: "ticket-selection-test",
          champ_intrus: "ignore",
        }),
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      selection_required: false,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
      tenant: BETA,
      memberships: [ALPHA, BETA],
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-acces-nouveau");
    expect(JSON.stringify(corps)).not.toContain(
      "jeton-rafraichissement-nouveau",
    );
    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(2);
    expect(cookies.some((cookie) => cookie.startsWith("saas_access="))).toBe(
      true,
    );
    expect(cookies.some((cookie) => cookie.startsWith("saas_refresh="))).toBe(
      true,
    );

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/select-tenant");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBeUndefined();
    expect(JSON.parse(String(init.body))).toEqual({
      selection_ticket: "ticket-selection-test",
      tenant_id: "t-2",
    });
  });

  it("bascule via switch-tenant avec le jeton du cookie de session, sans exposer le jeton", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        reponseApi(200, corpsSessionOuverte(BETA, [ALPHA, BETA])),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ tenant_id: "t-2" }),
        cookie: "autre=1; saas_access=jeton-acces-cookie; theme=clair",
      }),
    );

    expect(reponse.status).toBe(200);
    const texteReponse = JSON.stringify(await reponse.json());
    expect(texteReponse).not.toContain("jeton-acces-cookie");
    expect(texteReponse).not.toContain("jeton-acces-nouveau");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/switch-tenant");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(JSON.parse(String(init.body))).toEqual({ tenant_id: "t-2" });
  });

  it("ouvre l'école au compte qui vient de se connecter, même si une autre session est restée ouverte", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        reponseApi(200, corpsSessionOuverte(BETA, [ALPHA, BETA])),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          tenant_id: "t-2",
          selection_ticket: "ticket-selection-test",
        }),
        cookie: "saas_access=acces-d-un-collegue; saas_refresh=autre-session",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(appelsApi(fetchMock)).toEqual([["select-tenant", undefined]]);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({
      selection_ticket: "ticket-selection-test",
      tenant_id: "t-2",
    });
  });

  it("prolonge la session avant une bascule quand son accès a expiré, et garde les cookies de la nouvelle école", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(200, PROLONGATION))
      .mockResolvedValueOnce(
        reponseApi(200, corpsSessionOuverte(BETA, [ALPHA, BETA])),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ tenant_id: "t-2" }),
        cookie: "saas_refresh=r-bascule",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(appelsApi(fetchMock)).toEqual([
      ["refresh", undefined],
      ["switch-tenant", "Bearer acces-prolonge"],
    ]);
    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(2);
    expect(cookies[0]).toContain("saas_access=jeton-acces-nouveau");
    expect(cookies[1]).toContain("saas_refresh=jeton-rafraichissement-nouveau");
  });

  it("refuse sans cookie ni ticket sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ tenant_id: "t-2" }),
      }),
    );

    expect(reponse.status).toBe(401);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie un 403 TENANT_NOT_AUTHORIZED tel quel", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "TENANT_NOT_AUTHORIZED",
      message: "Vous n'êtes pas autorisé à accéder à cet établissement.",
      details: [],
      request_id: "req_1",
      trace_id: "trace_1",
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(403, corpsErreur)),
    );

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          tenant_id: "t-3",
          selection_ticket: "ticket-selection-test",
        }),
      }),
    );

    expect(reponse.status).toBe(403);
    expect(await reponse.json()).toEqual(JSON.parse(corpsErreur));
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await selectionPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          tenant_id: "t-2",
          selection_ticket: "ticket-selection-test",
        }),
      }),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(JSON.stringify(corps)).not.toContain("ECONNREFUSED");
  });

  it("refuse un corps non JSON sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await selectionPOST(
      requete(ROUTE, { method: "POST", corps: "{ pas du json" }),
    );

    expect(reponse.status).toBe(400);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("BFF — session courante", () => {
  const ROUTE = "/api/auth/session";

  it("refuse sans cookie de session sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(requete(ROUTE));

    expect(reponse.status).toBe(401);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie le jeton du cookie en Bearer et ne renvoie que le contexte public", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          user_id: "u-1",
          email: "directeur@ecole.rdc",
          tenant: ALPHA,
          memberships: [ALPHA, BETA],
          access_token: "jeton-qui-ne-doit-pas-fuiter",
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionGET(
      requete(ROUTE, { cookie: "saas_access=jeton-acces-cookie" }),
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
    expect(JSON.stringify(corps)).not.toContain("jeton-qui-ne-doit-pas-fuiter");
    expect(JSON.stringify(corps)).not.toContain("champ_intrus");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/session");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("relaie un 401 SESSION_INVALID de l'API", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "SESSION_INVALID",
      message: "Votre session n'est pas valide. Connectez-vous à nouveau.",
      details: [],
      request_id: null,
      trace_id: null,
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, corpsErreur)),
    );

    const reponse = await sessionGET(
      requete(ROUTE, { cookie: "saas_access=jeton-perime" }),
    );

    expect(reponse.status).toBe(401);
    expect(await reponse.json()).toEqual(JSON.parse(corpsErreur));
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await sessionGET(
      requete(ROUTE, { cookie: "saas_access=jeton-acces-cookie" }),
    );

    expect(reponse.status).toBe(503);
    expect((await reponse.json()).code).toBe("SERVICE_UNAVAILABLE");
  });
});

describe("BFF — déconnexion", () => {
  const ROUTE = "/api/auth/logout";

  it("révoque la session côté API avec le jeton du cookie puis purge les cookies", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(reponseApi(204, ""));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await logoutPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: "saas_access=jeton-acces-cookie; saas_refresh=jeton-rafraichissement",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual({ deconnecte: true });
    const cookies = reponse.headers.getSetCookie();
    // Accès, rafraîchissement, le même à son ancien chemin, et le ticket d'une école
    // fermée : rien ne reste sur un poste partagé.
    expect(cookies).toHaveLength(4);
    expect(cookies.some((cookie) => cookie.startsWith("saas_sortie=;"))).toBe(
      true,
    );
    expect(
      cookies.some(
        (cookie) =>
          cookie.startsWith("saas_refresh=;") &&
          cookie.includes("Path=/api/auth;"),
      ),
    ).toBe(true);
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
    expect(cookieRafraichissement).toContain("Path=/api;");
    expect(cookieRafraichissement).toContain("Max-Age=0");
    expect(cookieRafraichissement).toContain("HttpOnly");
    expect(cookieRafraichissement).toContain("SameSite=Lax");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/logout");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("ferme aussi la session côté serveur quand son accès a expiré", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(200, PROLONGATION))
      .mockResolvedValueOnce(reponseApi(204, ""));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await logoutPOST(
      requete(ROUTE, { method: "POST", cookie: "saas_refresh=r-sortie" }),
    );

    expect(reponse.status).toBe(200);
    expect(appelsApi(fetchMock)).toEqual([
      ["refresh", undefined],
      ["logout", "Bearer acces-prolonge"],
    ]);
    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(4);
    for (const cookie of cookies) expect(cookie).toContain("Max-Age=0");
  });

  it("purge les cookies même sans cookie envoyé ou quand l'API est injoignable", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    let reponse = await logoutPOST(
      requete(ROUTE, { method: "POST" }),
    );
    expect(reponse.status).toBe(200);
    expect(reponse.headers.getSetCookie()).toHaveLength(4);
    expect(fetchMock).not.toHaveBeenCalled();

    vi.stubEnv("API_URL", "http://backend.test");
    fetchMock.mockRejectedValueOnce(new Error("ECONNREFUSED"));
    reponse = await logoutPOST(
      requete(ROUTE, {
        method: "POST",
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );
    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({ deconnecte: true });
    expect(reponse.headers.getSetCookie()).toHaveLength(4);
  });
});
