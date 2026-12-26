import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as tenantsGET } from "@/app/api/platform/tenants/route";
import { POST as transitionPOST } from "@/app/api/platform/tenants/[tenantId]/[action]/route";
import { MESSAGE_CYCLE_VIE_INDISPONIBLE } from "@/lib/auth/bff-plateforme";

/**
 * Relais BFF du cycle de vie d'un établissement (US-05-02, FR-SAAS-004,
 * FR-SAAS-005, UX-PLT-04) : liste assainie, transitions motivées (identifiant
 * UUID, action en liste blanche, motif 5 à 500 caractères), transmission du
 * cookie `HttpOnly`, purge sur `401`, refus métier relayés et pannes amont
 * traduites génériquement. Aucune donnée réelle.
 */

const COOKIE_ACCES = "saas_access=jeton-acces-cookie";
const TENANT_ID = "0195f000-0000-7000-8000-000000000100";

const TENANT_ACTIF = {
  id: TENANT_ID,
  code: "ecole-horizons-123456789abc",
  name: "École Les Horizons",
  status: "active",
  establishment_type: "mixte",
  country: "CD",
  domain: "ecole-horizons.cd",
  activated_at: "2026-12-01T10:00:00Z",
  suspended_at: null,
  archived_at: null,
  created_at: "2026-11-20T09:00:00Z",
  updated_at: "2026-12-01T10:00:00Z",
};

const TENANT_SUSPENDU = {
  ...TENANT_ACTIF,
  status: "suspended",
  suspended_at: "2026-12-23T12:00:00Z",
  updated_at: "2026-12-23T12:00:00Z",
};

function requeteSur(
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

describe("BFF — liste des établissements de la plateforme", () => {
  it("relaie GET /api/v1/platform/tenants avec le cookie et assainit la liste", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          items: [TENANT_ACTIF, TENANT_SUSPENDU],
          page: 3,
          page_size: 25,
          total: 52,
          champ_interne: "ne-doit-pas-revenir",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await tenantsGET(
      requeteSur(
        "/api/platform/tenants?q=lumiere&status=active&page=3&inconnu=1",
        { cookie: COOKIE_ACCES },
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      items: [TENANT_ACTIF, TENANT_SUSPENDU],
      page: 3,
      page_size: 25,
      total: 52,
    });
    expect(JSON.stringify(corps)).not.toContain("champ_interne");
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(
      "http://backend.test/api/v1/platform/tenants?q=lumiere&status=active&page=3",
    );
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("refuse sans cookie sans appeler l'API et purge sur 401", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    let reponse = await tenantsGET(
      requeteSur("/api/platform/tenants"),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();

    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, erreurApiJson("SESSION_INVALID"))),
    );
    reponse = await tenantsGET(
      requeteSur("/api/platform/tenants", { cookie: COOKIE_ACCES }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("relaie 403 et traduit 500 en 503 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN")))
        .mockResolvedValueOnce(
          reponseApi(500, "panique interne: détail sensible"),
        ),
    );
    let reponse = await tenantsGET(
      requeteSur("/api/platform/tenants", { cookie: COOKIE_ACCES }),
    );
    expect(reponse.status).toBe(403);
    expect((await reponse.json()).code).toBe("FORBIDDEN");

    reponse = await tenantsGET(
      requeteSur("/api/platform/tenants", { cookie: COOKIE_ACCES }),
    );
    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_CYCLE_VIE_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("détail sensible");
  });

  it("refuse une réponse 200 mal formée en 502 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const enveloppe = { page: 1, page_size: 25, total: 1 };
    for (const charge of [
      {},
      { ...enveloppe, items: "pas-un-tableau" },
      { items: [TENANT_ACTIF] },
      { ...enveloppe, items: [{ ...TENANT_ACTIF, status: "inconnu" }] },
      { ...enveloppe, items: [{ ...TENANT_ACTIF, created_at: null }] },
    ]) {
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(reponseApi(200, JSON.stringify(charge))),
      );
      const reponse = await tenantsGET(
        requeteSur("/api/platform/tenants", { cookie: COOKIE_ACCES }),
      );
      expect(reponse.status).toBe(502);
      expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    }
  });
});

describe("BFF — transitions de cycle de vie d'un établissement", () => {
  it("relaie une transition motivée et assainit la réponse", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          tenant: TENANT_SUSPENDU,
          previous_status: "active",
          sessions_revoked: 2,
          champ_interne: "ne-doit-pas-revenir",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await transitionPOST(
      requeteSur(`/api/platform/tenants/${TENANT_ID}/suspend`, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          reason: "  Suspension pour impayés  ",
          extra: "ignore",
        }),
      }),
      { params: Promise.resolve({ tenantId: TENANT_ID, action: "suspend" }) },
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      tenant: TENANT_SUSPENDU,
      previous_status: "active",
      sessions_revoked: 2,
    });
    expect(JSON.stringify(corps)).not.toContain("champ_interne");

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(
      `http://backend.test/api/v1/platform/tenants/${TENANT_ID}/suspend`,
    );
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(init.body))).toEqual({
      reason: "Suspension pour impayés",
    });
  });

  it("refuse identifiant invalide, action inconnue et motif invalide sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    let reponse = await transitionPOST(
      requeteSur("/api/platform/tenants/pas-un-uuid/suspend", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ reason: "Motif valide pour le test" }),
      }),
      { params: Promise.resolve({ tenantId: "pas-un-uuid", action: "suspend" }) },
    );
    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("TENANT_NOT_FOUND");

    reponse = await transitionPOST(
      requeteSur(`/api/platform/tenants/${TENANT_ID}/supprimer`, {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ reason: "Motif valide pour le test" }),
      }),
      { params: Promise.resolve({ tenantId: TENANT_ID, action: "supprimer" }) },
    );
    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("TENANT_NOT_FOUND");

    for (const { corps, status } of [
      { corps: "pas-json", status: 400 },
      { corps: "[]", status: 400 },
      { corps: JSON.stringify({}), status: 400 },
      { corps: JSON.stringify({ reason: 42 }), status: 400 },
      { corps: JSON.stringify({ reason: "ok" }), status: 400 },
      { corps: JSON.stringify({ reason: "a".repeat(501) }), status: 400 },
      {
        corps: JSON.stringify({ reason: "Motif valide", bourrage: "x".repeat(5_000) }),
        status: 413,
      },
    ]) {
      reponse = await transitionPOST(
        requeteSur(`/api/platform/tenants/${TENANT_ID}/suspend`, {
          method: "POST",
          cookie: COOKIE_ACCES,
          corps,
        }),
        { params: Promise.resolve({ tenantId: TENANT_ID, action: "suspend" }) },
      );
      expect(reponse.status).toBe(status);
      expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse sans cookie, purge sur 401 et relaie les erreurs métier", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    let reponse = await transitionPOST(
      requeteSur(`/api/platform/tenants/${TENANT_ID}/suspend`, {
        method: "POST",
        corps: JSON.stringify({ reason: "Motif valide pour le test" }),
      }),
      { params: Promise.resolve({ tenantId: TENANT_ID, action: "suspend" }) },
    );
    expect(reponse.status).toBe(401);
    expect(fetchMock).not.toHaveBeenCalled();

    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMulti = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(401, erreurApiJson("SESSION_INVALID")))
      .mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN")))
      .mockResolvedValueOnce(reponseApi(404, erreurApiJson("TENANT_NOT_FOUND")))
      .mockResolvedValueOnce(reponseApi(409, erreurApiJson("TENANT_STATE_INVALID")))
      .mockResolvedValueOnce(reponseApi(422, erreurApiJson("VALIDATION_ERROR")))
      .mockResolvedValueOnce(
        reponseApi(500, "panique interne: détail sensible"),
      )
      .mockResolvedValueOnce(
        reponseApi(
          200,
          JSON.stringify({
            tenant: TENANT_SUSPENDU,
            previous_status: "active",
            sessions_revoked: -1,
          }),
        ),
      );
    vi.stubGlobal("fetch", fetchMulti);

    const attendus: Array<[number, string]> = [
      [401, "SESSION_INVALID"],
      [403, "FORBIDDEN"],
      [404, "TENANT_NOT_FOUND"],
      [409, "TENANT_STATE_INVALID"],
      [422, "VALIDATION_ERROR"],
      [503, "SERVICE_UNAVAILABLE"],
      [502, "INTERNAL_ERROR"],
    ];
    for (const [status, code] of attendus) {
      reponse = await transitionPOST(
        requeteSur(`/api/platform/tenants/${TENANT_ID}/suspend`, {
          method: "POST",
          cookie: COOKIE_ACCES,
          corps: JSON.stringify({ reason: "Motif valide pour le test" }),
        }),
        { params: Promise.resolve({ tenantId: TENANT_ID, action: "suspend" }) },
      );
      expect(reponse.status).toBe(status);
      const corps = await reponse.json();
      expect(corps.code).toBe(code);
      if (status === 401) verifierPurge(reponse.headers.getSetCookie());
      if (status === 503) {
        expect(corps.message).toBe(MESSAGE_CYCLE_VIE_INDISPONIBLE);
        expect(JSON.stringify(corps)).not.toContain("détail sensible");
      }
    }
  });
});
