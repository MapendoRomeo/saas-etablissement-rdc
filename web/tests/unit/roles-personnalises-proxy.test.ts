import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as permissionsGET } from "@/app/api/permissions/route";
import {
  GET as rolesCustomGET,
  POST as rolesCustomPOST,
} from "@/app/api/roles/custom/route";
import {
  DELETE as roleCustomDELETE,
  GET as roleCustomGET,
  PUT as roleCustomPUT,
} from "@/app/api/roles/custom/[id]/route";
import { POST as roleActivatePOST } from "@/app/api/roles/custom/[id]/activate/route";
import { POST as roleDeactivatePOST } from "@/app/api/roles/custom/[id]/deactivate/route";

/**
 * Relais BFF des rôles personnalisés et du catalogue des permissions
 * (US-03-02, US-03-03, US-03-04, FR-IAM-005, FR-IAM-006, FR-IAM-008,
 * UX-IAM-04/05) : en-tête `Authorization: Bearer` issu du cookie `HttpOnly`,
 * refus sans cookie, purge sur `401` amont, assainissement strict (aucune
 * permission `saas.*`, portée `tenant` ou `restricted` cohérente avec ses
 * cibles, `attributable` restreint au catalogue sans doublon), identifiant non
 * UUID refusé sans appel API, saisie relayée sans clés superflues (portée
 * comprise), filtre `?scope_type=&scope_id=` validé puis relayé, `?confirmer=`
 * relayé pour la suppression.
 */

const ROLE_ID = "0195f0a0-0000-7000-8000-000000000001";
const ROLE_ID_2 = "0195f0a0-0000-7000-8000-000000000002";
const CAMPUS_ID = "0195f0a0-0000-7000-8000-0000000000a1";
const CLASSE_ID = "0195f0a0-0000-7000-8000-0000000000a2";

const ROLE = {
  id: ROLE_ID,
  code: "SURVEILLANT_ADJOINT",
  name: "Surveillant adjoint",
  description: "Aide à la surveillance des présences.",
  active: true,
  scope: "tenant",
  scopes: [],
  permissions: ["attendance.read", "student.read"],
  used: false,
  used_count: 0,
  created_at: "2026-12-20T10:00:00Z",
  updated_at: "2026-12-20T10:00:00Z",
};

const ROLE_RESTREINT = {
  ...ROLE,
  id: ROLE_ID_2,
  code: "SURVEILLANT_ZONE",
  name: "Surveillant de zone",
  scope: "restricted",
  scopes: [
    { type: "grade", id: null },
    { type: "campus", id: CAMPUS_ID },
  ],
};

const COOKIE_ACCES = "saas_access=jeton-acces-cookie";

const CORPS_ERREUR_SESSION = JSON.stringify({
  code: "SESSION_INVALID",
  message: "Votre session n'est pas valide. Connectez-vous à nouveau.",
  details: [],
  request_id: null,
  trace_id: null,
});

function requete(
  chemin: string,
  options?: { method?: string; cookie?: string; corps?: string },
): Request {
  const headers: Record<string, string> = {};
  if (options?.cookie) {
    headers.Cookie = options.cookie;
  }
  if (options?.corps !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  return new Request(`http://localhost:3000${chemin}`, {
    method: options?.method ?? "GET",
    headers,
    body: options?.corps,
  });
}

function contexte(id: string) {
  return { params: Promise.resolve({ id }) };
}

function reponseApi(status: number, texte: string): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(),
    text: async () => texte,
  } as Response;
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

describe("BFF — catalogue des permissions de tenant", () => {
  it("relaie le catalogue assaini avec le jeton d'accès en en-tête", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          permissions: [
            {
              code: "student.read",
              domain: "student",
              description: "Consulter les élèves.",
              is_global: false,
              tenant_id: "t-1",
            },
            {
              code: "attendance.read",
              domain: "attendance",
              description: "Consulter les présences.",
              is_global: false,
            },
          ],
          attributable: ["attendance.read", "student.read"],
          total: 2,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await permissionsGET(
      requete("/api/permissions", { cookie: `autre=1; ${COOKIE_ACCES}` }),
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps).toEqual({
      permissions: [
        {
          code: "student.read",
          domain: "student",
          description: "Consulter les élèves.",
        },
        {
          code: "attendance.read",
          domain: "attendance",
          description: "Consulter les présences.",
        },
      ],
      attributable: ["attendance.read", "student.read"],
    });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("is_global");
    expect(texte).not.toContain("total");

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/permissions");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("rejette une permission saas.* dans le catalogue amont", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          200,
          JSON.stringify({
            permissions: [
              {
                code: "saas.tenant.read",
                domain: "saas",
                description: "Permission plateforme.",
              },
            ],
          }),
        ),
      ),
    );

    const reponse = await permissionsGET(
      requete("/api/permissions", { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(502);
    const corps = await reponse.json();
    expect(corps.code).toBe("INTERNAL_ERROR");
    expect(JSON.stringify(corps)).not.toContain("saas.");
  });

  it("rejette un champ attributable absent, hors catalogue, en doublon ou saas.*", async () => {
    const catalogue = [
      {
        code: "student.read",
        domain: "student",
        description: "Consulter les élèves.",
      },
    ];
    for (const donnees of [
      { permissions: catalogue },
      { permissions: catalogue, attributable: "student.read" },
      { permissions: catalogue, attributable: ["grade.delete"] },
      { permissions: catalogue, attributable: ["student.read", "student.read"] },
      { permissions: catalogue, attributable: ["saas.tenant.read"] },
      { permissions: catalogue, attributable: [""] },
    ]) {
      vi.stubEnv("API_URL", "http://backend.test");
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(
          reponseApi(200, JSON.stringify(donnees)),
        ),
      );

      const reponse = await permissionsGET(
        requete("/api/permissions", { cookie: COOKIE_ACCES }),
      );

      expect(reponse.status).toBe(502);
      const corps = await reponse.json();
      expect(corps.code).toBe("INTERNAL_ERROR");
      expect(JSON.stringify(corps)).not.toContain("saas.");
    }
  });
});

describe("BFF — rôles personnalisés", () => {
  it("relaie la liste assainie sans les champs internes", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          roles: [{ ...ROLE, tenant_id: "t-1", created_by: "u-1" }],
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await rolesCustomGET(
      requete("/api/roles/custom", { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({ roles: [ROLE] });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("tenant_id");
    expect(texte).not.toContain("created_by");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/roles/custom");
    expect(init.method).toBe("GET");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
  });

  it("relaie la création avec une saisie assainie et renvoie 201", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(201, JSON.stringify({ role: ROLE })),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await rolesCustomPOST(
      requete("/api/roles/custom", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          code: "SURVEILLANT_ADJOINT",
          name: "Surveillant adjoint",
          description: "Aide à la surveillance des présences.",
          permissions: ["attendance.read", "student.read"],
          tenant_id: "t-pirate",
          scope: "saas",
          is_system: true,
        }),
      }),
    );

    expect(reponse.status).toBe(201);
    const corps = await reponse.json();
    expect(corps).toEqual({ role: ROLE });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/roles/custom");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      code: "SURVEILLANT_ADJOINT",
      name: "Surveillant adjoint",
      description: "Aide à la surveillance des présences.",
      permissions: ["attendance.read", "student.read"],
      scopes: [],
    });
    expect((init.headers as Record<string, string>)["Content-Type"]).toBe(
      "application/json",
    );
  });

  it("relaie la modification sans le code (immuable)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(200, JSON.stringify({ role: { ...ROLE, active: false } })),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await roleCustomPUT(
      requete(`/api/roles/custom/${ROLE_ID}`, {
        method: "PUT",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          code: "AUTRE_CODE",
          name: "Surveillant adjoint",
          description: "Description mise à jour.",
          permissions: ["attendance.read"],
        }),
      }),
      contexte(ROLE_ID),
    );

    expect(reponse.status).toBe(200);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(`http://backend.test/api/v1/roles/custom/${ROLE_ID}`);
    expect(init.method).toBe("PUT");
    expect(JSON.parse(String(init.body))).toEqual({
      code: "AUTRE_CODE",
      name: "Surveillant adjoint",
      description: "Description mise à jour.",
      permissions: ["attendance.read"],
      scopes: [],
    });
  });

  it("relaie le détail et les bascules d'activation", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(200, JSON.stringify({ role: ROLE })))
      .mockResolvedValueOnce(
        reponseApi(200, JSON.stringify({ role: { ...ROLE, active: false } })),
      )
      .mockResolvedValueOnce(reponseApi(200, JSON.stringify({ role: ROLE })));
    vi.stubGlobal("fetch", fetchMock);

    const detail = await roleCustomGET(
      requete(`/api/roles/custom/${ROLE_ID}`, { cookie: COOKIE_ACCES }),
      contexte(ROLE_ID),
    );
    expect(detail.status).toBe(200);
    expect((await detail.json()).role.id).toBe(ROLE_ID);

    const desactivation = await roleDeactivatePOST(
      requete(`/api/roles/custom/${ROLE_ID}/deactivate`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      contexte(ROLE_ID),
    );
    expect(desactivation.status).toBe(200);
    expect((await desactivation.json()).role.active).toBe(false);

    const activation = await roleActivatePOST(
      requete(`/api/roles/custom/${ROLE_ID}/activate`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      contexte(ROLE_ID),
    );
    expect(activation.status).toBe(200);
    expect((await activation.json()).role.active).toBe(true);

    const appels = fetchMock.mock.calls.map((appel) => {
      const [url, init] = appel as [string, RequestInit];
      return `${init.method} ${url}`;
    });
    expect(appels).toEqual([
      `GET http://backend.test/api/v1/roles/custom/${ROLE_ID}`,
      `POST http://backend.test/api/v1/roles/custom/${ROLE_ID}/deactivate`,
      `POST http://backend.test/api/v1/roles/custom/${ROLE_ID}/activate`,
    ]);
  });

  it("relaie la suppression avec ?confirmer= et le 204 sans corps", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(
          409,
          JSON.stringify({
            code: "ROLE_IN_USE",
            message: "Le rôle est utilisé.",
            details: ["1 invitation"],
            request_id: "req_roles_2",
            trace_id: "trace-test",
          }),
        ),
      )
      .mockResolvedValueOnce(reponseApi(204, ""));
    vi.stubGlobal("fetch", fetchMock);

    const refus = await roleCustomDELETE(
      requete(`/api/roles/custom/${ROLE_ID}`, {
        method: "DELETE",
        cookie: COOKIE_ACCES,
      }),
      contexte(ROLE_ID),
    );
    expect(refus.status).toBe(409);
    expect((await refus.json()).code).toBe("ROLE_IN_USE");

    const ok = await roleCustomDELETE(
      requete(
        `/api/roles/custom/${ROLE_ID}?confirmer=${encodeURIComponent("SURVEILLANT_ADJOINT")}`,
        { method: "DELETE", cookie: COOKIE_ACCES },
      ),
      contexte(ROLE_ID),
    );
    expect(ok.status).toBe(204);
    expect(await ok.text()).toBe("");
    expect(ok.headers.get("Cache-Control")).toBe("no-store");

    const urls = fetchMock.mock.calls.map((appel) => {
      const [url, init] = appel as [string, RequestInit];
      return `${init.method} ${url}`;
    });
    expect(urls).toEqual([
      `DELETE http://backend.test/api/v1/roles/custom/${ROLE_ID}`,
      `DELETE http://backend.test/api/v1/roles/custom/${ROLE_ID}?confirmer=SURVEILLANT_ADJOINT`,
    ]);
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await rolesCustomGET(requete("/api/roles/custom"));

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

    const reponse = await rolesCustomGET(
      requete("/api/roles/custom", { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });

  it("transmet la preuve d'identité et la redemande sans fermer la session", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        reponseApi(401, JSON.stringify({ code: "STEP_UP_REQUIRED" })),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await roleActivatePOST(
      requete(`/api/roles/custom/${ROLE_ID}/activate`, {
        method: "POST",
        cookie: `${COOKIE_ACCES}; saas_stepup=preuve-recente`,
      }),
      contexte(ROLE_ID),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("STEP_UP_REQUIRED");
    expect(reponse.headers.getSetCookie()).toEqual([]);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(new Headers(init.headers).get("X-Step-Up-Token")).toBe(
      "preuve-recente",
    );
  });

  it("refuse un identifiant qui n'est pas un UUID sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await roleCustomGET(
      requete("/api/roles/custom/pas-un-uuid", { cookie: COOKIE_ACCES }),
      contexte("pas-un-uuid"),
    );

    expect(reponse.status).toBe(404);
    const corps = await reponse.json();
    expect(corps.code).toBe("ROLE_NOT_FOUND");
    expect(corps.message).toBe("Le rôle personnalisé demandé est introuvable.");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejette une saisie non JSON, invalide ou trop volumineuse", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const nonJson = await rolesCustomPOST(
      requete("/api/roles/custom", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: "{oups",
      }),
    );
    expect(nonJson.status).toBe(400);

    const champsInvalides = await rolesCustomPOST(
      requete("/api/roles/custom", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          name: "Rôle",
          description: "Description",
          permissions: "attendance.read",
        }),
      }),
    );
    expect(champsInvalides.status).toBe(400);

    const tropVolumineux = await rolesCustomPOST(
      requete("/api/roles/custom", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          name: "Rôle",
          description: "x".repeat(40_000),
          permissions: ["attendance.read"],
        }),
      }),
    );
    expect(tropVolumineux.status).toBe(413);

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejette un rôle amont hors portée tenant ou avec permission saas.*", async () => {
    for (const role of [
      { ...ROLE, scope: "saas" },
      { ...ROLE, permissions: ["saas.tenant.read"] },
      { ...ROLE, code: "SUPER_ADMIN" },
      { ...ROLE, used_count: -1 },
      { ...ROLE, name: "" },
      { ...ROLE, scope: "restricted", scopes: [] },
      { ...ROLE, scope: "tenant", scopes: [{ type: "grade", id: null }] },
      {
        ...ROLE,
        scope: "restricted",
        scopes: [{ type: "matiere", id: null }],
      },
      {
        ...ROLE,
        scope: "restricted",
        scopes: [{ type: "grade", id: "pas-un-uuid" }],
      },
      {
        ...ROLE,
        scope: "restricted",
        scopes: [
          { type: "grade", id: null },
          { type: "grade", id: null },
        ],
      },
    ]) {
      vi.stubEnv("API_URL", "http://backend.test");
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(
          reponseApi(200, JSON.stringify({ role })),
        ),
      );

      const reponse = await roleCustomGET(
        requete(`/api/roles/custom/${ROLE_ID}`, { cookie: COOKIE_ACCES }),
        contexte(ROLE_ID),
      );

      expect(reponse.status).toBe(502);
      const corps = await reponse.json();
      expect(corps.code).toBe("INTERNAL_ERROR");
      expect(JSON.stringify(corps)).not.toContain("saas.");
      expect(JSON.stringify(corps)).not.toContain("SUPER_ADMIN");
    }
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

    const reponse = await roleCustomGET(
      requete(`/api/roles/custom/${ROLE_ID}`, { cookie: COOKIE_ACCES }),
      contexte(ROLE_ID),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(
      "Les rôles personnalisés sont momentanément indisponibles.",
    );
    expect(JSON.stringify(corps)).not.toContain("connection pool");
  });

  it("relaie le 404 amont d'un rôle d'un autre établissement", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          404,
          JSON.stringify({
            code: "ROLE_NOT_FOUND",
            message: "Le rôle personnalisé demandé est introuvable.",
            details: [],
            request_id: "req_roles_3",
            trace_id: "trace-test",
          }),
        ),
      ),
    );

    const reponse = await roleCustomGET(
      requete(`/api/roles/custom/${ROLE_ID_2}`, { cookie: COOKIE_ACCES }),
      contexte(ROLE_ID_2),
    );

    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("ROLE_NOT_FOUND");
  });

  it("assainit une portée restreinte triée et relaie les portées à la modification", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(
          200,
          JSON.stringify({
            role: { ...ROLE_RESTREINT, tenant_id: "t-1" },
          }),
        ),
      )
      .mockResolvedValueOnce(
        reponseApi(
          200,
          JSON.stringify({
            role: {
              ...ROLE_RESTREINT,
              scopes: [{ type: "class", id: CLASSE_ID }],
            },
          }),
        ),
      );
    vi.stubGlobal("fetch", fetchMock);

    const detail = await roleCustomGET(
      requete(`/api/roles/custom/${ROLE_ID_2}`, { cookie: COOKIE_ACCES }),
      contexte(ROLE_ID_2),
    );
    expect(detail.status).toBe(200);
    expect((await detail.json()).role).toEqual({
      ...ROLE_RESTREINT,
      scopes: [
        { type: "campus", id: CAMPUS_ID },
        { type: "grade", id: null },
      ],
    });

    const modification = await roleCustomPUT(
      requete(`/api/roles/custom/${ROLE_ID_2}`, {
        method: "PUT",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          name: "Surveillant de zone",
          description: "Surveillance limitée à une classe.",
          permissions: ["attendance.read", "student.read"],
          scopes: [{ type: "class", id: CLASSE_ID }],
          tenant_id: "t-pirate",
        }),
      }),
      contexte(ROLE_ID_2),
    );
    expect(modification.status).toBe(200);
    expect((await modification.json()).role.scope).toBe("restricted");

    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(init.method).toBe("PUT");
    expect(url).toBe(`http://backend.test/api/v1/roles/custom/${ROLE_ID_2}`);
    expect(JSON.parse(String(init.body))).toEqual({
      name: "Surveillant de zone",
      description: "Surveillance limitée à une classe.",
      permissions: ["attendance.read", "student.read"],
      scopes: [{ type: "class", id: CLASSE_ID }],
    });
  });

  it("valide puis relaie le filtre de portée de la liste", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(200, JSON.stringify({ roles: [ROLE_RESTREINT] })),
    );
    vi.stubGlobal("fetch", fetchMock);

    const filtre = await rolesCustomGET(
      requete(
        `/api/roles/custom?scope_type=class&scope_id=${CLASSE_ID}`,
        { cookie: COOKIE_ACCES },
      ),
    );
    expect(filtre.status).toBe(200);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(init.method).toBe("GET");
    expect(url).toBe(
      `http://backend.test/api/v1/roles/custom?scope_type=class&scope_id=${CLASSE_ID}`,
    );
    expect((await filtre.json()).roles[0].scope).toBe("restricted");

    fetchMock.mockClear();
    for (const requeteInvalide of [
      "/api/roles/custom?scope_type=tenant",
      `/api/roles/custom?scope_id=${CLASSE_ID}`,
      "/api/roles/custom?scope_type=grade&scope_id=pas-un-uuid",
    ]) {
      const reponseInvalide = await rolesCustomGET(
        requete(requeteInvalide, { cookie: COOKIE_ACCES }),
      );
      expect(reponseInvalide.status).toBe(400);
      expect((await reponseInvalide.json()).code).toBe("VALIDATION_ERROR");
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejette une portée de saisie invalide sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    const base = {
      name: "Rôle",
      description: "Description",
      permissions: ["attendance.read"],
    };
    for (const scopes of [
      "grade",
      [{ type: "tenant" }],
      [{ type: "matiere" }],
      [{ type: "grade", id: "pas-un-uuid" }],
      [{ type: "grade", cible: "x" }],
      ["grade"],
    ]) {
      const reponse = await rolesCustomPOST(
        requete("/api/roles/custom", {
          method: "POST",
          cookie: COOKIE_ACCES,
          corps: JSON.stringify({ ...base, scopes }),
        }),
      );
      expect(reponse.status).toBe(400);
      expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });
});
