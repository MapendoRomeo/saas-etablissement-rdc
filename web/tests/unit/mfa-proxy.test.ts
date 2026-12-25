import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as loginPOST } from "@/app/api/auth/login/route";
import { GET as mfaGET } from "@/app/api/auth/mfa/route";
import { POST as enrollPOST } from "@/app/api/auth/mfa/enroll/route";
import { POST as confirmPOST } from "@/app/api/auth/mfa/confirm/route";
import { POST as verifyPOST } from "@/app/api/auth/mfa/verify/route";
import { POST as stepUpPOST } from "@/app/api/auth/step-up/route";

/**
 * Relais BFF MFA TOTP et step-up (US-02-08, UX-AUTH-03/04/09, FR-AUTH-006) :
 * tickets courts sans jeton de session, cookies `HttpOnly`, retrait des
 * jetons des corps, jeton de step-up conservé dans un cookie `HttpOnly`,
 * `Retry-After` relayé, erreurs génériques sans fuite.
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
    access_token: "jeton-acces-mfa",
    refresh_token: "jeton-rafraichissement-mfa",
    token_type: "Bearer",
    expires_in: 900,
    refresh_expires_in: 2592000,
    user_id: "u-1",
    email: "directeur@ecole.rdc",
    tenant,
    memberships,
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — connexion avec MFA", () => {
  it("relaie un défi MFA sans jeton ni cookie de session", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          mfa_required: true,
          mfa_ticket: "ticket-defi-court",
          mfa_expires_in: 300,
          user_id: "u-1",
          email: "directeur@ecole.rdc",
          access_token: "jeton-qui-ne-doit-pas-fuiter",
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await loginPOST(
      requete("/api/auth/login", {
        method: "POST",
        corps: JSON.stringify({
          email: "directeur@ecole.rdc",
          password: "mot-de-passe-de-test",
        }),
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.getSetCookie()).toEqual([]);
    const corps = await reponse.json();
    expect(corps).toEqual({
      mfa_required: true,
      mfa_ticket: "ticket-defi-court",
      mfa_expires_in: 300,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-qui-ne-doit-pas-fuiter");
    expect(JSON.stringify(corps)).not.toContain("champ_intrus");
  });

  it("relaie un enrôlement MFA obligatoire sans jeton ni cookie de session", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          mfa_enrollment_required: true,
          mfa_enrollment_ticket: "ticket-enrolement-court",
          mfa_enrollment_expires_in: 600,
          user_id: "u-1",
          email: "directeur@ecole.rdc",
          access_token: "jeton-qui-ne-doit-pas-fuiter",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await loginPOST(
      requete("/api/auth/login", {
        method: "POST",
        corps: JSON.stringify({
          email: "directeur@ecole.rdc",
          password: "mot-de-passe-de-test",
        }),
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.getSetCookie()).toEqual([]);
    const corps = await reponse.json();
    expect(corps).toEqual({
      mfa_enrollment_required: true,
      mfa_enrollment_ticket: "ticket-enrolement-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-qui-ne-doit-pas-fuiter");
  });
});

describe("BFF — vérification du second facteur", () => {
  const ROUTE = "/api/auth/mfa/verify";

  it("relaie ticket et code, pose les cookies de session et retire les jetons", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        reponseApi(200, corpsSessionOuverte(ALPHA, [ALPHA])),
      );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await verifyPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          mfa_ticket: "ticket-defi-court",
          code: "123456",
          recovery_code: "AAAAA-BBBBB",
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
      tenant: ALPHA,
      memberships: [ALPHA],
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-acces-mfa");
    expect(JSON.stringify(corps)).not.toContain("jeton-rafraichissement-mfa");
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
    expect(url).toBe("http://backend.test/api/v1/auth/mfa/verify");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBeUndefined();
    expect(JSON.parse(String(init.body))).toEqual({
      mfa_ticket: "ticket-defi-court",
      code: "123456",
      recovery_code: "AAAAA-BBBBB",
    });
  });

  it("relaie un code de secours seul et un ticket de sélection sans cookie", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          selection_required: true,
          selection_ticket: "ticket-selection-mfa",
          selection_expires_in: 300,
          user_id: "u-1",
          email: "directeur@ecole.rdc",
          memberships: [ALPHA, BETA],
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await verifyPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          mfa_ticket: "ticket-defi-court",
          recovery_code: "CCCCC-DDDDD",
        }),
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.getSetCookie()).toEqual([]);
    expect(await reponse.json()).toEqual({
      selection_required: true,
      selection_ticket: "ticket-selection-mfa",
      selection_expires_in: 300,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
      memberships: [ALPHA, BETA],
    });
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({
      mfa_ticket: "ticket-defi-court",
      recovery_code: "CCCCC-DDDDD",
    });
  });

  it("relaie un 429 TOO_MANY_ATTEMPTS avec Retry-After et un 401 MFA_CODE_INVALID", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const corpsLimite = JSON.stringify({
      code: "TOO_MANY_ATTEMPTS",
      message: "Trop de tentatives.",
      details: [],
      request_id: null,
      trace_id: null,
    });
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(
          reponseApi(429, corpsLimite, { "Retry-After": "5" }),
        )
        .mockResolvedValueOnce(
          reponseApi(
            401,
            JSON.stringify({
              code: "MFA_CODE_INVALID",
              message: "Code de vérification invalide ou expiré.",
              details: [],
              request_id: null,
              trace_id: null,
            }),
          ),
        ),
    );

    let reponse = await verifyPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ mfa_ticket: "ticket", code: "000000" }),
      }),
    );
    expect(reponse.status).toBe(429);
    expect(reponse.headers.get("Retry-After")).toBe("5");
    expect((await reponse.json()).code).toBe("TOO_MANY_ATTEMPTS");

    reponse = await verifyPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ mfa_ticket: "ticket", code: "000000" }),
      }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("MFA_CODE_INVALID");
  });

  it("renvoie 503 générique quand l'API est injoignable et 400 sur corps invalide", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));

    let reponse = await verifyPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ mfa_ticket: "ticket", code: "123456" }),
      }),
    );
    expect(reponse.status).toBe(503);
    expect((await reponse.json()).code).toBe("SERVICE_UNAVAILABLE");

    reponse = await verifyPOST(
      requete(ROUTE, { method: "POST", corps: "{ pas du json" }),
    );
    expect(reponse.status).toBe(400);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
  });
});

describe("BFF — état MFA et enrôlement", () => {
  it("lit l'état MFA avec le jeton du cookie et ne renvoie que les champs publics", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          mfa_enabled: false,
          mfa_required: false,
          recovery_codes_remaining: 0,
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await mfaGET(
      requete("/api/auth/mfa", { cookie: "saas_access=jeton-acces-cookie" }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual({
      mfa_enabled: false,
      mfa_required: false,
      recovery_codes_remaining: 0,
    });
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/mfa");
    expect(init.method ?? "GET").toBe("GET");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
  });

  it("refuse l'état MFA sans cookie sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await mfaGET(requete("/api/auth/mfa"));

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("démarre l'enrôlement avec le cookie de session et assainit la réponse", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          manual_key: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
          otpauth_uri:
            "otpauth://totp/Saas:%20ecole?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Saas",
          issuer: "Saas Établissement",
          account_name: "directeur@ecole.rdc",
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await enrollPOST(
      requete("/api/auth/mfa/enroll", {
        method: "POST",
        corps: JSON.stringify({}),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({
      manual_key: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
      otpauth_uri:
        "otpauth://totp/Saas:%20ecole?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Saas",
      issuer: "Saas Établissement",
      account_name: "directeur@ecole.rdc",
    });
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/mfa/enroll");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
    expect(JSON.parse(String(init.body))).toEqual({});
  });

  it("démarre l'enrôlement avec le ticket court quand aucun cookie n'est présent", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          manual_key: "CLE-MANUELLE-BASE32-DE-TEST-0000000",
          otpauth_uri: "otpauth://totp/Saas:owner?secret=CLE",
          issuer: "Saas Établissement",
          account_name: "owner@ecole.rdc",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await enrollPOST(
      requete("/api/auth/mfa/enroll", {
        method: "POST",
        corps: JSON.stringify({ enrollment_ticket: "ticket-enrolement-court" }),
      }),
    );

    expect(reponse.status).toBe(200);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect((init.headers as Record<string, string>).Authorization).toBeUndefined();
    expect(JSON.parse(String(init.body))).toEqual({
      enrollment_ticket: "ticket-enrolement-court",
    });
  });

  it("refuse l'enrôlement sans cookie ni ticket sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await enrollPOST(
      requete("/api/auth/mfa/enroll", {
        method: "POST",
        corps: JSON.stringify({}),
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("BFF — confirmation d'enrôlement", () => {
  const ROUTE = "/api/auth/mfa/confirm";

  it("relaie ticket et code, pose les cookies de session et conserve les codes de secours", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          enabled: true,
          recovery_codes: ["AAAAA-BBBBB", "CCCCC-DDDDD"],
          selection_required: false,
          access_token: "jeton-acces-mfa",
          refresh_token: "jeton-rafraichissement-mfa",
          token_type: "Bearer",
          expires_in: 900,
          refresh_expires_in: 2592000,
          user_id: "u-1",
          email: "directeur@ecole.rdc",
          tenant: ALPHA,
          memberships: [ALPHA],
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await confirmPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          enrollment_ticket: "ticket-enrolement-court",
          code: "123456",
          champ_intrus: "ignore",
        }),
      }),
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps).toEqual({
      enabled: true,
      recovery_codes: ["AAAAA-BBBBB", "CCCCC-DDDDD"],
      selection_required: false,
      user_id: "u-1",
      email: "directeur@ecole.rdc",
      tenant: ALPHA,
      memberships: [ALPHA],
    });
    expect(JSON.stringify(corps)).not.toContain("jeton-acces-mfa");
    expect(JSON.stringify(corps)).not.toContain("jeton-rafraichissement-mfa");
    expect(reponse.headers.getSetCookie()).toHaveLength(2);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/mfa/confirm");
    expect((init.headers as Record<string, string>).Authorization).toBeUndefined();
    expect(JSON.parse(String(init.body))).toEqual({
      enrollment_ticket: "ticket-enrolement-court",
      code: "123456",
    });
  });

  it("confirme par session avec le cookie et ne renvoie que enabled et recovery_codes", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          enabled: true,
          recovery_codes: ["AAAAA-BBBBB"],
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await confirmPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ code: "123456" }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.getSetCookie()).toEqual([]);
    expect(await reponse.json()).toEqual({
      enabled: true,
      recovery_codes: ["AAAAA-BBBBB"],
    });
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
    expect(JSON.parse(String(init.body))).toEqual({ code: "123456" });
  });

  it("relaie les erreurs (401, 429 + Retry-After) et refuse sans session ni ticket", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(
          401,
          JSON.stringify({
            code: "MFA_CODE_INVALID",
            message: "Code de vérification invalide ou expiré.",
            details: [],
            request_id: null,
            trace_id: null,
          }),
        ),
      )
      .mockResolvedValueOnce(
        reponseApi(
          429,
          JSON.stringify({
            code: "TOO_MANY_ATTEMPTS",
            message: "Trop de tentatives.",
            details: [],
            request_id: null,
            trace_id: null,
          }),
          { "Retry-After": "5" },
        ),
      );
    vi.stubGlobal("fetch", fetchMock);

    let reponse = await confirmPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ code: "000000" }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("MFA_CODE_INVALID");

    reponse = await confirmPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ code: "000000" }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );
    expect(reponse.status).toBe(429);
    expect(reponse.headers.get("Retry-After")).toBe("5");

    const fetchAvant = fetchMock.mock.calls.length;
    reponse = await confirmPOST(
      requete(ROUTE, { method: "POST", corps: JSON.stringify({ code: "123456" }) }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock.mock.calls.length).toBe(fetchAvant);
  });
});

describe("BFF — identité confirmée pour ajouter un second facteur", () => {
  const ETAPES = [
    { route: "/api/auth/mfa/enroll", POST: enrollPOST, corps: {} },
    {
      route: "/api/auth/mfa/confirm",
      POST: confirmPOST,
      corps: { code: "123456" },
    },
  ];
  const A_CONFIRMER = {
    code: "STEP_UP_REQUIRED",
    message: "Une réauthentification récente est requise pour cette action.",
    details: [],
    request_id: null,
    trace_id: null,
  };

  it.each(ETAPES)(
    "$route présente à l'API la confirmation de la session",
    async ({ route, POST, corps }) => {
      const fetchMock = vi.fn().mockResolvedValue(reponseApi(200, "{}"));
      vi.stubGlobal("fetch", fetchMock);

      await POST(
        requete(route, {
          method: "POST",
          corps: JSON.stringify(corps),
          cookie: "saas_access=jeton-acces; saas_stepup=jeton-confirmation",
        }),
      );

      const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
      expect(new Headers(init.headers).get("X-Step-Up-Token")).toBe(
        "jeton-confirmation",
      );
    },
  );

  it.each(ETAPES)(
    "$route laisse passer la demande de confirmation sans toucher à la session",
    async ({ route, POST, corps }) => {
      vi.stubGlobal(
        "fetch",
        vi
          .fn()
          .mockResolvedValue(reponseApi(401, JSON.stringify(A_CONFIRMER))),
      );

      const reponse = await POST(
        requete(route, {
          method: "POST",
          corps: JSON.stringify(corps),
          cookie: "saas_access=jeton-acces",
        }),
      );

      expect(reponse.status).toBe(401);
      expect(await reponse.json()).toEqual(A_CONFIRMER);
      expect(reponse.headers.getSetCookie()).toEqual([]);
    },
  );

  it.each(ETAPES)(
    "$route suit le ticket de la connexion, même si une autre session est restée ouverte",
    async ({ route, POST, corps }) => {
      const fetchMock = vi.fn().mockResolvedValue(reponseApi(200, "{}"));
      vi.stubGlobal("fetch", fetchMock);

      await POST(
        requete(route, {
          method: "POST",
          corps: JSON.stringify({ ...corps, enrollment_ticket: "ticket" }),
          cookie: "saas_access=autre-session; saas_stepup=jeton-confirmation",
        }),
      );

      const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
      const entetes = new Headers(init.headers);
      expect(entetes.has("Authorization")).toBe(false);
      expect(entetes.has("X-Step-Up-Token")).toBe(false);
      expect(JSON.parse(String(init.body))).toEqual({
        ...corps,
        enrollment_ticket: "ticket",
      });
    },
  );
});

describe("BFF — réauthentification (step-up)", () => {
  const ROUTE = "/api/auth/step-up";

  it("pose le jeton de step-up en cookie HttpOnly limité à /api et le retire du corps", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          step_up_token: "jeton-step-up-court",
          expires_in: 300,
          champ_intrus: "ignore",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await stepUpPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({
          password: "mot-de-passe-de-test",
          action: "factures.annuler",
          champ_intrus: "ignore",
        }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({ verified: true, expires_in: 300 });
    expect(JSON.stringify(corps)).not.toContain("jeton-step-up-court");

    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(1);
    expect(cookies[0]).toMatch(/^saas_stepup=jeton-step-up-court;/);
    expect(cookies[0]).toContain("Path=/api;");
    expect(cookies[0]).toContain("Max-Age=300");
    expect(cookies[0]).toContain("HttpOnly");
    expect(cookies[0]).toContain("SameSite=Lax");

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("http://backend.test/api/v1/auth/step-up");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
    expect(JSON.parse(String(init.body))).toEqual({
      password: "mot-de-passe-de-test",
      action: "factures.annuler",
    });
  });

  it("refuse sans cookie de session sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await stepUpPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ password: "mot-de-passe-de-test" }),
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie les refus (401 STEP_UP_FAILED, 429 + Retry-After) sans poser de cookie", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(
          reponseApi(
            401,
            JSON.stringify({
              code: "STEP_UP_FAILED",
              message: "Réauthentification refusée.",
              details: [],
              request_id: null,
              trace_id: null,
            }),
          ),
        )
        .mockResolvedValueOnce(
          reponseApi(
            429,
            JSON.stringify({
              code: "TOO_MANY_ATTEMPTS",
              message: "Trop de tentatives.",
              details: [],
              request_id: null,
              trace_id: null,
            }),
            { "Retry-After": "5" },
          ),
        ),
    );

    let reponse = await stepUpPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ code: "000000" }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("STEP_UP_FAILED");
    expect(reponse.headers.getSetCookie()).toEqual([]);

    reponse = await stepUpPOST(
      requete(ROUTE, {
        method: "POST",
        corps: JSON.stringify({ recovery_code: "AAAAA-BBBBB" }),
        cookie: "saas_access=jeton-acces-cookie",
      }),
    );
    expect(reponse.status).toBe(429);
    expect(reponse.headers.get("Retry-After")).toBe("5");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });
});
