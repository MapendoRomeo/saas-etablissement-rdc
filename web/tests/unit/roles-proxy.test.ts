import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as rolesGET } from "@/app/api/roles/route";

/**
 * Relais BFF des rôles système de tenant (US-03-01, FR-IAM-004, FR-IAM-012,
 * PRD § 9) : liste assainie des rôles système, en-tête `Authorization: Bearer`
 * issu du cookie `HttpOnly`, refus sans cookie, purge sur `401` de l'API,
 * rejet de tout rôle SaaS ou permission `saas.*` et traduction générique des
 * pannes amont.
 */

function requete(cookie?: string): Request {
  const headers: Record<string, string> = {};
  if (cookie) {
    headers.Cookie = cookie;
  }
  return new Request("http://localhost:3000/api/roles", {
    method: "GET",
    headers,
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

const ROLE_DIRECTEUR = {
  code: "DIRECTEUR",
  name: "Directeur",
  description: "Direction de l'école fondamentale.",
  secondary_only: false,
  permissions: ["audit.read", "payroll.approve"],
};

const ROLE_PERSONNEL = {
  code: "PERSONNEL",
  name: "Personnel",
  description: "Aucun accès implicite.",
  secondary_only: false,
  permissions: [],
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
  expect(cookies.some((cookie) => cookie.startsWith("saas_access=;"))).toBe(
    true,
  );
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

describe("BFF — rôles système de tenant", () => {
  it("relaie la liste assainie avec le jeton d'accès en en-tête", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          roles: [
            { ...ROLE_DIRECTEUR, is_system: true, tenant_id: "t-1" },
            ROLE_PERSONNEL,
          ],
          total: 2,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await rolesGET(
      requete(`autre=1; ${COOKIE_ACCES}; theme=clair`),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({ roles: [ROLE_DIRECTEUR, ROLE_PERSONNEL] });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("is_system");
    expect(texte).not.toContain("total");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/roles");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes.Accept).toBe("application/json");
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await rolesGET(requete());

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

    const reponse = await rolesGET(requete(COOKIE_ACCES));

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

    const reponse = await rolesGET(requete(COOKIE_ACCES));

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(
      "Le catalogue des rôles est momentanément indisponible.",
    );
    expect(JSON.stringify(corps)).not.toContain("connection pool");
  });

  it("traduit une API injoignable en 503 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    const reponse = await rolesGET(requete(COOKIE_ACCES));

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(
      "Le catalogue des rôles est momentanément indisponible.",
    );
  });

  it("rejette un rôle SaaS ou une permission saas.* dans la réponse amont", async () => {
    for (const role of [
      { ...ROLE_DIRECTEUR, code: "SUPER_ADMIN" },
      { ...ROLE_DIRECTEUR, permissions: ["saas.tenant.read"] },
      { ...ROLE_DIRECTEUR, permissions: "audit.read" },
      { ...ROLE_DIRECTEUR, name: "" },
    ]) {
      vi.stubEnv("API_URL", "http://backend.test");
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(
          reponseApi(200, JSON.stringify({ roles: [role] })),
        ),
      );

      const reponse = await rolesGET(requete(COOKIE_ACCES));

      expect(reponse.status).toBe(502);
      const corps = await reponse.json();
      expect(corps.code).toBe("INTERNAL_ERROR");
      expect(JSON.stringify(corps)).not.toContain("SUPER_ADMIN");
      expect(JSON.stringify(corps)).not.toContain("saas.");
    }
  });

  it("rejette une réponse non JSON", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(200, "<html>oups</html>")),
    );

    const reponse = await rolesGET(requete(COOKIE_ACCES));

    expect(reponse.status).toBe(502);
    const corps = await reponse.json();
    expect(corps.code).toBe("INTERNAL_ERROR");
  });
});
