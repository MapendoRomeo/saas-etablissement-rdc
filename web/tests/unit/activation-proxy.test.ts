import { afterEach, describe, expect, it, vi } from "vitest";
import { POST } from "@/app/api/invitations/accept/route";

/**
 * Relais BFF `POST /api/invitations/accept` (US-02-01) : transmis uniquement
 * des champs attendus vers l'API interne, passthrough d'une réponse JSON,
 * et erreurs génériques sans fuite d'information.
 */

const JETON = "11111111-1111-1111-1111-111111111111." + "a".repeat(64);

function requete(corps: string): Request {
  return new Request("http://localhost:3000/api/invitations/accept", {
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

describe("BFF — activation d'invitation", () => {
  it("relaie seulement token et password vers l'API et renvoie la réponse sans cache", async () => {
    vi.stubEnv("API_URL", "http://backend.test/");
    const corpsSucces = JSON.stringify({
      user_id: "u-1",
      tenant_id: "t-1",
      membership_id: "m-1",
      role_code: "ENSEIGNANT",
      account_created: true,
      password_set: true,
      tenant_active: true,
    });
    const fetchMock = vi
      .fn()
      .mockResolvedValue(reponseApi(200, corpsSucces));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await POST(
      requete(
        JSON.stringify({
          token: JETON,
          password: "NouveauMotDePasse2026!",
          champ_intrus: "ignore",
        }),
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual(JSON.parse(corpsSucces));

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/invitations/accept");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      token: JETON,
      password: "NouveauMotDePasse2026!",
    });
  });

  it("relaie les erreurs métier de l'API sans modifier le code stable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsErreur = JSON.stringify({
      code: "INVITATION_INVALID",
      message: "Cette invitation est invalide, expirée ou a déjà été utilisée.",
      details: [],
      request_id: "req_1",
      trace_id: "trace_1",
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(404, corpsErreur)),
    );

    const reponse = await POST(
      requete(JSON.stringify({ token: JETON, password: "x" })),
    );

    expect(reponse.status).toBe(404);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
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
      requete(JSON.stringify({ token: JETON, password: "a".repeat(10_000) })),
    );

    expect(reponse.status).toBe(413);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("renvoie 503 générique quand l'API est injoignable", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await POST(
      requete(JSON.stringify({ token: JETON, password: "NouveauMotDePasse2026!" })),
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
      vi.fn().mockResolvedValue(reponseApi(502, "<html>Bad Gateway</html>")),
    );

    const reponse = await POST(
      requete(JSON.stringify({ token: JETON, password: "NouveauMotDePasse2026!" })),
    );

    expect(reponse.status).toBe(502);
    const corps = await reponse.json();
    expect(corps.code).toBe("INTERNAL_ERROR");
    expect(JSON.stringify(corps)).not.toContain("Bad Gateway");
  });
});
