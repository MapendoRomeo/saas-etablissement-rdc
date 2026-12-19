import { afterEach, describe, expect, it, vi } from "vitest";
import { POST } from "@/app/api/auth/login/route";

/**
 * Relais BFF `POST /api/auth/login` (US-02-02) : transmission des seuls champs
 * attendus vers l'API interne, passthrough d'une réponse JSON, propagation de
 * `Retry-After` en cas de limitation et erreurs génériques sans fuite.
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
  it("relaie seulement email et password vers l'API et renvoie la réponse sans cache", async () => {
    vi.stubEnv("API_URL", "http://backend.test/");
    const corpsSucces = JSON.stringify({
      user_id: "u-1",
      email: "eleve@ecole.rdc",
      memberships: [
        {
          membership_id: "m-1",
          tenant_id: "t-1",
          tenant_name: "École Alpha",
        },
      ],
    });
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(200, corpsSucces));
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
    expect(await reponse.json()).toEqual(JSON.parse(corpsSucces));

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/login");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "eleve@ecole.rdc",
      password: "MotDePasse2026!",
    });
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
