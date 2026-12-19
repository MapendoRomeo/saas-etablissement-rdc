import { afterEach, describe, expect, it, vi } from "vitest";
import { POST } from "@/app/api/auth/login/route";

/**
 * Relais BFF `POST /api/auth/login` (US-02-02, US-02-04) : transmission des
 * seuls champs attendus vers l'API interne, cookies `HttpOnly` des jetons avec
 * retrait des jetons du corps JSON, relais du ticket de sélection court pour
 * plusieurs appartenances, propagation de `Retry-After` en cas de limitation
 * et erreurs génériques sans fuite.
 */

function requete(corps: string): Request {
  return new Request("http://localhost:3000/api/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: corps,
  });
}

function reponseApi(
  status: number,
  texte: string,
  entetes: Record<string, string> = {},
): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(entetes),
    text: async () => texte,
  } as Response;
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — connexion", () => {
  it("relaie seulement email et password, pose les cookies HttpOnly et retire les jetons du corps", async () => {
    vi.stubEnv("API_URL", "http://backend.test/");
    const appartenance = {
      membership_id: "m-1",
      tenant_id: "t-1",
      tenant_name: "École Alpha",
    };
    const corpsApi = JSON.stringify({
      selection_required: false,
      access_token: "jeton-acces-test",
      refresh_token: "jeton-rafraichissement-test",
      token_type: "Bearer",
      expires_in: 900,
      refresh_expires_in: 2592000,
      user_id: "u-1",
      email: "eleve@ecole.rdc",
      tenant: appartenance,
      memberships: [appartenance],
    });
    const fetchMock = vi.fn().mockResolvedValue(reponseApi(200, corpsApi));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await POST(
      requete(
        JSON.stringify({
          email: "eleve@ecole.rdc",
          password: "MotDePasse2026!",
          champ_intrus: "ignore",
        }),
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");

    const corps = await reponse.json();
    expect(corps).toEqual({
      selection_required: false,
      user_id: "u-1",
      email: "eleve@ecole.rdc",
      tenant: appartenance,
      memberships: [appartenance],
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-acces-test");
    expect(JSON.stringify(corps)).not.toContain("jeton-rafraichissement-test");

    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(2);
    const cookieAcces = cookies.find((cookie) =>
      cookie.startsWith("saas_access="),
    );
    const cookieRafraichissement = cookies.find((cookie) =>
      cookie.startsWith("saas_refresh="),
    );
    expect(cookieAcces).toBeDefined();
    expect(cookieAcces).toContain("saas_access=jeton-acces-test");
    expect(cookieAcces).toContain("Path=/;");
    expect(cookieAcces).toContain("Max-Age=900");
    expect(cookieAcces).toContain("HttpOnly");
    expect(cookieAcces).toContain("SameSite=Lax");
    expect(cookieAcces).not.toContain("jeton-rafraichissement-test");
    expect(cookieRafraichissement).toBeDefined();
    expect(cookieRafraichissement).toContain(
      "saas_refresh=jeton-rafraichissement-test",
    );
    expect(cookieRafraichissement).toContain("Path=/api/auth;");
    expect(cookieRafraichissement).toContain("Max-Age=2592000");
    expect(cookieRafraichissement).toContain("HttpOnly");
    expect(cookieRafraichissement).toContain("SameSite=Lax");
    expect(cookieRafraichissement).not.toContain("jeton-acces-test");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/login");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "eleve@ecole.rdc",
      password: "MotDePasse2026!",
    });
  });

  it("relaie le ticket de sélection court sans poser de cookie pour plusieurs appartenances", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsApi = JSON.stringify({
      selection_required: true,
      selection_ticket: "ticket-selection-test",
      selection_expires_in: 300,
      user_id: "u-1",
      email: "eleve@ecole.rdc",
      memberships: [
        { membership_id: "m-1", tenant_id: "t-1", tenant_name: "École Alpha" },
        { membership_id: "m-2", tenant_id: "t-2", tenant_name: "École Bêta" },
      ],
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(200, corpsApi)),
    );

    const reponse = await POST(
      requete(
        JSON.stringify({
          email: "eleve@ecole.rdc",
          password: "MotDePasse2026!",
        }),
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.getSetCookie()).toEqual([]);
    const corps = await reponse.json();
    expect(corps).toEqual(JSON.parse(corpsApi));
    expect(corps).not.toHaveProperty("access_token");
    expect(corps).not.toHaveProperty("refresh_token");
  });

  it("renvoie 502 générique pour un succès incomplet ou une session sans jetons", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    fetchMock.mockResolvedValueOnce(
      reponseApi(
        200,
        JSON.stringify({
          user_id: "u-1",
          email: "eleve@ecole.rdc",
          memberships: [],
        }),
      ),
    );
    let reponse = await POST(
      requete(JSON.stringify({ email: "eleve@ecole.rdc", password: "x" })),
    );
    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.getSetCookie()).toEqual([]);

    fetchMock.mockResolvedValueOnce(
      reponseApi(
        200,
        JSON.stringify({
          selection_required: false,
          user_id: "u-1",
          email: "eleve@ecole.rdc",
          tenant: {
            membership_id: "m-1",
            tenant_id: "t-1",
            tenant_name: "École Alpha",
          },
          memberships: [
            {
              membership_id: "m-1",
              tenant_id: "t-1",
              tenant_name: "École Alpha",
            },
          ],
        }),
      ),
    );
    reponse = await POST(
      requete(JSON.stringify({ email: "eleve@ecole.rdc", password: "x" })),
    );
    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("relaie les erreurs métier et l'en-tête Retry-After sans modifier le code stable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "TOO_MANY_ATTEMPTS",
      message:
        "Trop de tentatives de connexion. Réessayez dans quelques instants.",
      details: [],
      request_id: "req_1",
      trace_id: "trace_1",
    });
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(reponseApi(429, corpsErreur, { "Retry-After": "10" })),
    );

    const reponse = await POST(
      requete(JSON.stringify({ email: "eleve@ecole.rdc", password: "x" })),
    );

    expect(reponse.status).toBe(429);
    expect(reponse.headers.get("Retry-After")).toBe("10");
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual(JSON.parse(corpsErreur));
  });

  it("relaie un 401 INVALID_CREDENTIALS tel quel", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "INVALID_CREDENTIALS",
      message: "Adresse e-mail ou mot de passe incorrect.",
      details: [],
      request_id: "req_2",
      trace_id: "trace_2",
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, corpsErreur)),
    );

    const reponse = await POST(
      requete(JSON.stringify({ email: "eleve@ecole.rdc", password: "x" })),
    );

    expect(reponse.status).toBe(401);
    expect(await reponse.json()).toEqual(JSON.parse(corpsErreur));
  });

  it("refuse un corps non JSON sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await POST(requete("{ pas du json"));

    expect(reponse.status).toBe(400);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse un corps trop volumineux sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await POST(
      requete(JSON.stringify({ email: "a@ecole.rdc", password: "a".repeat(10_000) })),
    );

    expect(reponse.status).toBe(413);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await POST(
      requete(
        JSON.stringify({ email: "eleve@ecole.rdc", password: "MotDePasse2026!" }),
      ),
    );

    expect(reponse.status).toBe(503);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(JSON.stringify(corps)).not.toContain("ECONNREFUSED");
  });

  it("renvoie 502 générique quand l'API répond autre chose que du JSON", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(reponseApi(502, "<html>Bad Gateway</html>")),
    );

    const reponse = await POST(
      requete(
        JSON.stringify({ email: "eleve@ecole.rdc", password: "MotDePasse2026!" }),
      ),
    );

    expect(reponse.status).toBe(502);
    const corps = await reponse.json();
    expect(corps.code).toBe("INTERNAL_ERROR");
    expect(JSON.stringify(corps)).not.toContain("Bad Gateway");
  });
});
