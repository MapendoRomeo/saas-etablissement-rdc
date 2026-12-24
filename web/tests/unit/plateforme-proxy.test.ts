import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as tenantsPOST } from "@/app/api/platform/tenants/route";
import { MESSAGE_PROVISIONNEMENT_INDISPONIBLE } from "@/lib/auth/bff-plateforme";

/**
 * Relais BFF du provisionnement d'un établissement et de son administrateur
 * initial (US-05-01, FR-SAAS-001..003, FR-SAAS-011, UX-PLAT-01) : transmission
 * du cookie `HttpOnly` en `Authorization: Bearer`, liste blanche de la saisie,
 * suppression du jeton brut `invitation_token`, refus sans cookie, purge sur
 * `401`, pannes amont traduites génériquement et erreurs métier relayées.
 * Aucune donnée réelle.
 */

const COOKIE_ACCES = "saas_access=jeton-acces-cookie";

function requete(
  options: { method?: string; corps?: string; cookie?: string } = {},
): Request {
  const headers: Record<string, string> = {};
  if (options.corps !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  if (options.cookie) {
    headers.Cookie = options.cookie;
  }
  return new Request("http://localhost:3000/api/platform/tenants", {
    method: options.method ?? "POST",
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

const TENANT = {
  id: "0195f000-0000-7000-8000-000000000100",
  code: "ecole-horizons-123456789abc",
  name: "École Les Horizons",
  status: "configuration",
  establishment_type: "mixte",
  country: "CD",
  domain: "ecole-horizons.cd",
};

const INVITATION = {
  id: "0195f000-0000-7000-8000-000000000110",
  tenant_id: TENANT.id,
  email: "direction@ecole-horizons.cd",
  role_code: "PROMOTEUR",
  expires_at: "2026-12-27T10:00:00Z",
  status: "pending",
  is_initial_admin: true,
};

function corpsSaisie(surcharge: Record<string, unknown> = {}): string {
  return JSON.stringify({
    name: "École Les Horizons",
    establishment_type: "mixte",
    country: "CD",
    domain: "ecole-horizons.cd",
    initial_admin_email: "direction@ecole-horizons.cd",
    expires_in_hours: 72,
    ...surcharge,
  });
}

function erreurApiJson(code: string, message = "Erreur métier."): string {
  return JSON.stringify({
    code,
    message,
    details: [],
    request_id: null,
    trace_id: null,
  });
}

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

describe("BFF — provisionnement d'un établissement", () => {
  it("relaie une liste blanche de la saisie et retire le jeton brut de la réponse", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        201,
        JSON.stringify({
          tenant: TENANT,
          invitation: INVITATION,
          invitation_token: "jeton-brut-qui-ne-doit-jamais-revenir",
          invitation_email_sent: true,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await tenantsPOST(
      requete({
        cookie: COOKIE_ACCES,
        corps: corpsSaisie({
          name: "  École Les Horizons  ",
          establishment_type: "  mixte ",
          country: " cd ",
          domain: " ecole-horizons.cd ",
          initial_admin_email: " direction@ecole-horizons.cd ",
          tenant_id: "autre-tenant",
          is_owner: true,
        }),
      }),
    );

    expect(reponse.status).toBe(201);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      tenant: TENANT,
      invitation: INVITATION,
      invitation_email_sent: true,
    });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("jeton-brut-qui-ne-doit-jamais-revenir");
    expect(texte).not.toContain("autre-tenant");
    expect(texte).not.toContain("is_owner");

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/platform/tenants");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(init.body))).toEqual({
      name: "École Les Horizons",
      establishment_type: "mixte",
      country: "cd",
      domain: "ecole-horizons.cd",
      initial_admin_email: "direction@ecole-horizons.cd",
      expires_in_hours: 72,
    });
  });

  it("omet expires_in_hours quand il est absent", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        201,
        JSON.stringify({
          tenant: TENANT,
          invitation: INVITATION,
          invitation_token: "jeton-brut",
          invitation_email_sent: false,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const saisie = JSON.parse(corpsSaisie()) as Record<string, unknown>;
    delete saisie.expires_in_hours;
    const reponse = await tenantsPOST(
      requete({ cookie: COOKIE_ACCES, corps: JSON.stringify(saisie) }),
    );

    expect(reponse.status).toBe(201);
    expect((await reponse.json()).invitation_email_sent).toBe(false);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).not.toHaveProperty(
      "expires_in_hours",
    );
  });

  it("refuse les saisies invalides sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    const base = JSON.parse(corpsSaisie()) as Record<string, unknown>;

    const cas: Array<{ corps: string; status: number }> = [
      { corps: "pas-json", status: 400 },
      { corps: "[]", status: 400 },
      { corps: JSON.stringify({}), status: 400 },
      {
        corps: JSON.stringify({ ...base, name: undefined }),
        status: 400,
      },
      {
        corps: JSON.stringify({ ...base, domain: 42 }),
        status: 400,
      },
      {
        corps: JSON.stringify({ ...base, expires_in_hours: "72" }),
        status: 400,
      },
      {
        corps: JSON.stringify({ ...base, expires_in_hours: 0 }),
        status: 400,
      },
      {
        corps: JSON.stringify({ ...base, expires_in_hours: 1.5 }),
        status: 400,
      },
      {
        corps: JSON.stringify({ ...base, bourrage: "x".repeat(8_500) }),
        status: 413,
      },
    ];

    for (const { corps, status } of cas) {
      const reponse = await tenantsPOST(
        requete({ cookie: COOKIE_ACCES, corps }),
      );
      expect(reponse.status).toBe(status);
      expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await tenantsPOST(requete({ corps: corpsSaisie() }));

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          401,
          JSON.stringify({
            code: "SESSION_INVALID",
            message: "Votre session n'est pas valide.",
            details: [],
            request_id: null,
            trace_id: null,
          }),
        ),
      ),
    );

    const reponse = await tenantsPOST(
      requete({ cookie: COOKIE_ACCES, corps: corpsSaisie() }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("relaie les refus métier (403, 409 domaine utilisé, 422)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN")))
      .mockResolvedValueOnce(
        reponseApi(409, erreurApiJson("DOMAIN_ALREADY_USED")),
      )
      .mockResolvedValueOnce(
        reponseApi(422, erreurApiJson("VALIDATION_ERROR")),
      );
    vi.stubGlobal("fetch", fetchMock);

    const attendus: Array<[number, string]> = [
      [403, "FORBIDDEN"],
      [409, "DOMAIN_ALREADY_USED"],
      [422, "VALIDATION_ERROR"],
    ];
    for (const [status, code] of attendus) {
      const reponse = await tenantsPOST(
        requete({ cookie: COOKIE_ACCES, corps: corpsSaisie() }),
      );
      expect(reponse.status).toBe(status);
      expect((await reponse.json()).code).toBe(code);
      expect(reponse.headers.getSetCookie()).toEqual([]);
    }
  });

  it("traduit une panne amont en 503 générique sans fuite du corps brut", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(reponseApi(500, "panique interne: pool saturé")),
    );

    const reponse = await tenantsPOST(
      requete({ cookie: COOKIE_ACCES, corps: corpsSaisie() }),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_PROVISIONNEMENT_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("pool saturé");
  });

  it("refuse une réponse 201 inattendue ou incomplète en 502 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const invalides = [
      { tenant: TENANT, invitation: INVITATION },
      {
        tenant: { ...TENANT, status: "active" },
        invitation: INVITATION,
        invitation_email_sent: true,
      },
      {
        tenant: TENANT,
        invitation: { ...INVITATION, is_initial_admin: false },
        invitation_email_sent: true,
      },
      {
        tenant: { ...TENANT, establishment_type: "universite" },
        invitation: INVITATION,
        invitation_email_sent: true,
      },
    ];
    for (const charge of invalides) {
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(reponseApi(201, JSON.stringify(charge))),
      );
      const reponse = await tenantsPOST(
        requete({ cookie: COOKIE_ACCES, corps: corpsSaisie() }),
      );
      expect(reponse.status).toBe(502);
      expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    }
  });
});
