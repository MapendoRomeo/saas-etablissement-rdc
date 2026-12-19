import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as verifierPOST } from "@/app/api/auth/verify-email/route";
import { POST as renvoyerPOST } from "@/app/api/auth/resend-verification/route";

/**
 * Relais BFF de vérification d'e-mail (US-02-03, UX-AUTH-06) :
 * `POST /api/auth/verify-email` et `POST /api/auth/resend-verification`.
 * Seul le champ attendu est relayé vers l'API interne, une réponse JSON est
 * renvoyée telle quelle sans cache, et les échecs restent génériques.
 */

const JETON = "b".repeat(64);

function requete(url: string, corps: string): Request {
  return new Request(`http://localhost:3000${url}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: corps,
  });
}

function reponseApi(status: number, texte: string): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    text: async () => texte,
  } as Response;
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — vérification d'e-mail", () => {
  const ROUTE = "/api/auth/verify-email";

  it("relaie seulement token vers l'API et renvoie la réponse sans cache", async () => {
    vi.stubEnv("API_URL", "http://backend.test/");
    const corpsSucces = JSON.stringify({ verified: true });
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(200, corpsSucces));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await verifierPOST(
      requete(ROUTE, JSON.stringify({ token: JETON, champ_intrus: "ignore" })),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual({ verified: true });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/verify-email");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({ token: JETON });
  });

  it("relaie les erreurs métier de l'API sans modifier le code stable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "EMAIL_VERIFICATION_TOKEN_EXPIRED",
      message: "Ce lien de vérification a expiré.",
      details: [],
      request_id: "req_1",
      trace_id: "trace_1",
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(410, corpsErreur)),
    );

    const reponse = await verifierPOST(requete(ROUTE, JSON.stringify({ token: JETON })));

    expect(reponse.status).toBe(410);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual(JSON.parse(corpsErreur));
  });

  it("refuse un corps non JSON sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await verifierPOST(requete(ROUTE, "{ pas du json"));

    expect(reponse.status).toBe(400);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse un corps trop volumineux sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await verifierPOST(
      requete(ROUTE, JSON.stringify({ token: "a".repeat(10_000) })),
    );

    expect(reponse.status).toBe(413);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await verifierPOST(requete(ROUTE, JSON.stringify({ token: JETON })));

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
      vi.fn().mockResolvedValue(reponseApi(502, "<html>Bad Gateway</html>")),
    );

    const reponse = await verifierPOST(requete(ROUTE, JSON.stringify({ token: JETON })));

    expect(reponse.status).toBe(502);
    const corps = await reponse.json();
    expect(corps.code).toBe("INTERNAL_ERROR");
    expect(JSON.stringify(corps)).not.toContain("Bad Gateway");
  });
});

describe("BFF — renvoi de l'e-mail de vérification", () => {
  const ROUTE = "/api/auth/resend-verification";

  it("relaie seulement email vers l'API et renvoie la réponse sans cache", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsSucces = JSON.stringify({
      message:
        "Si un compte non vérifié correspond à cette adresse, un e-mail de vérification a été envoyé.",
    });
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(202, corpsSucces));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await renvoyerPOST(
      requete(
        ROUTE,
        JSON.stringify({ email: "enseignant@example.rdc", champ_intrus: "x" }),
      ),
    );

    expect(reponse.status).toBe(202);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual(JSON.parse(corpsSucces));

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/resend-verification");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "enseignant@example.rdc",
    });
  });

  it("refuse un corps non JSON sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await renvoyerPOST(requete(ROUTE, "pas du json"));

    expect(reponse.status).toBe(400);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await renvoyerPOST(
      requete(ROUTE, JSON.stringify({ email: "enseignant@example.rdc" })),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(JSON.stringify(corps)).not.toContain("ECONNREFUSED");
  });
});
