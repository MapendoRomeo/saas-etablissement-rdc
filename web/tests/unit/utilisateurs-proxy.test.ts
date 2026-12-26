import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as usersGET } from "@/app/api/users/route";
import { GET as userGET } from "@/app/api/users/[id]/route";
import { POST as deactivatePOST } from "@/app/api/users/[id]/deactivate/route";
import { POST as archivePOST } from "@/app/api/users/[id]/archive/route";
import { GET as sessionsGET } from "@/app/api/users/[id]/sessions/route";
import { POST as revokeSessionsPOST } from "@/app/api/users/[id]/sessions/revoke/route";
import { GET as userRolesGET, POST as userRolesPOST } from "@/app/api/users/[id]/roles/route";
import { DELETE as userRoleDELETE } from "@/app/api/users/[id]/roles/[assignmentId]/route";
import {
  GET as invitationsGET,
  POST as invitationsPOST,
} from "@/app/api/invitations/route";
import {
  MESSAGE_ATTRIBUTION_ROLE_INTROUVABLE,
  MESSAGE_INVITATION_INDISPONIBLE,
  MESSAGE_ROLES_MEMBRE_INDISPONIBLE,
  MESSAGE_UTILISATEURS_INDISPONIBLE,
  MESSAGE_UTILISATEUR_INTROUVABLE,
} from "@/lib/auth/bff-utilisateurs";

/**
 * Relais BFF du cycle de vie des utilisateurs (US-03-05, US-03-06,
 * FR-IAM-001, FR-IAM-003, FR-IAM-007, FR-IAM-009, FR-IAM-011, FR-IAM-013,
 * FR-IAM-015, UX-IAM-01/02/03/06) : liste assainie des membres et invitations
 * en attente, fiche, désactivation, archivage logique, sessions d'un membre et
 * révocation, rôles attribués d'un membre (lecture, attribution, retrait) avec
 * liste blanche de la saisie et défense en profondeur sur les rôles SaaS,
 * création d'invitation avec suppression du jeton brut. En-tête
 * `Authorization: Bearer` issu du cookie `HttpOnly`, refus sans cookie ou avec
 * identifiant non UUID sans appel API, purge sur `401`, pannes amont traduites
 * génériquement et erreurs métier relayées telles quelles. Aucune donnée
 * réelle.
 */

const UUID = "0195f000-0000-7000-8000-000000000010";
const CONTEXTE = { params: Promise.resolve({ id: UUID }) };
const COOKIE_ACCES = "saas_access=jeton-acces-cookie";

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

const UTILISATEUR = {
  id: UUID,
  membership_id: "0195f000-0000-7000-8000-000000000020",
  email: "membre@example.rdc",
  display_name: "Ngandu Élodie",
  status: "active",
  is_owner: false,
  last_login_at: "2026-12-19T09:30:00Z",
  joined_at: "2026-12-01T08:00:00Z",
  invited_by: null,
  created_at: "2026-11-20T10:00:00Z",
  updated_at: "2026-12-01T08:00:00Z",
};

const INVITATION_EN_ATTENTE = {
  id: "0195f000-0000-7000-8000-000000000030",
  email: "invite@example.rdc",
  role_code: "ENSEIGNANT",
  expires_at: "2026-12-24T10:00:00Z",
  created_at: "2026-12-21T10:00:00Z",
};

const INVITATION_CREEE = {
  id: INVITATION_EN_ATTENTE.id,
  email: INVITATION_EN_ATTENTE.email,
  role_code: INVITATION_EN_ATTENTE.role_code,
  expires_at: INVITATION_EN_ATTENTE.expires_at,
  status: "pending",
};

const SESSION_MEMBRE = {
  id: "0195f000-0000-7000-8000-000000000040",
  current: false,
  device: "Chrome · Windows",
  agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0",
  ip_address: "203.0.113.10",
  created_at: "2026-12-18T08:00:00Z",
  last_activity_at: "2026-12-19T09:30:00Z",
  expires_at: "2026-12-19T10:00:00Z",
};

const CORPS_ERREUR_SESSION = JSON.stringify({
  code: "SESSION_INVALID",
  message: "Votre session n'est pas valide. Connectez-vous à nouveau.",
  details: [],
  request_id: null,
  trace_id: null,
});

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

function entetesAppel(fetchMock: ReturnType<typeof vi.fn>): {
  url: string;
  init: RequestInit;
} {
  const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
  return { url, init };
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("BFF — liste des utilisateurs", () => {
  it("relaie une page assainie avec les seuls paramètres de liste connus", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          items: [
            {
              ...UTILISATEUR,
              password_hash: "ne-doit-pas-fuiter",
              tenant_id: "champ-interne",
            },
          ],
          page: 2,
          page_size: 25,
          total: 101,
          debug: "champ-interne",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await usersGET(
      requete(
        `/api/users?q=%C3%89lodie&status=active&page=2&page_size=25&tenant_id=x&role=&sort=${"e".repeat(201)}`,
        { cookie: `autre=1; ${COOKIE_ACCES}` },
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      items: [UTILISATEUR],
      page: 2,
      page_size: 25,
      total: 101,
    });

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(
      "http://backend.test/api/v1/users?q=%C3%89lodie&status=active&page=2&page_size=25",
    );
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes.Accept).toBe("application/json");
  });

  it("relaie une page d'invitations en attente, sans jeton", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          items: [{ ...INVITATION_EN_ATTENTE, token_hash: "ne-doit-pas-fuiter" }],
          page: 1,
          page_size: 20,
          total: 1,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await invitationsGET(
      requete("/api/invitations?page_size=20", { cookie: COOKIE_ACCES }),
    );

    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({
      items: [INVITATION_EN_ATTENTE],
      page: 1,
      page_size: 20,
      total: 1,
    });
    expect(entetesAppel(fetchMock).url).toBe(
      "http://backend.test/api/v1/invitations?page_size=20",
    );
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await usersGET(requete("/api/users"));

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

    const reponse = await usersGET(requete("/api/users", { cookie: COOKIE_ACCES }));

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
        .mockResolvedValue(reponseApi(500, "panique interne: connection pool")),
    );

    const reponse = await usersGET(requete("/api/users", { cookie: COOKIE_ACCES }));

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_UTILISATEURS_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("connection pool");
  });

  it("relaie le refus de permission (403 FORBIDDEN) tel quel", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(403, erreurApiJson("FORBIDDEN"))),
    );

    const reponse = await usersGET(requete("/api/users", { cookie: COOKIE_ACCES }));

    expect(reponse.status).toBe(403);
    expect((await reponse.json()).code).toBe("FORBIDDEN");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("rejette une liste inexploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          reponseApi(
            200,
            JSON.stringify({
              items: [{ id: UUID }],
              page: 1,
              page_size: 25,
              total: 1,
            }),
          ),
        ),
    );

    const reponse = await usersGET(requete("/api/users", { cookie: COOKIE_ACCES }));

    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
  });
});

describe("BFF — fiche d'un utilisateur", () => {
  it("relaie la fiche assainie pour un UUID valide", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(200, JSON.stringify({ user: { ...UTILISATEUR, mfa_secret: "secret" } })),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userGET(
      requete(`/api/users/${UUID}`, { cookie: COOKIE_ACCES }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps).toEqual({ user: UTILISATEUR });
    expect(JSON.stringify(corps)).not.toContain("mfa_secret");
    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}`);
    expect(init.method).toBe("GET");
  });

  it("refuse un identifiant non UUID sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userGET(
      requete("/api/users/pas-un-uuid", { cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: "pas-un-uuid" }) },
    );

    expect(reponse.status).toBe(404);
    const corps = await reponse.json();
    expect(corps.code).toBe("USER_NOT_FOUND");
    expect(corps.message).toBe(MESSAGE_UTILISATEUR_INTROUVABLE);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie un membre d'un autre établissement en 404 USER_NOT_FOUND", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(404, erreurApiJson("USER_NOT_FOUND"))),
    );

    const reponse = await userGET(
      requete(`/api/users/${UUID}`, { cookie: COOKIE_ACCES }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("USER_NOT_FOUND");
  });
});

describe("BFF — désactivation et archivage", () => {
  it("relaie la désactivation et ne renvoie que l'utilisateur et le compteur", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          user: { ...UTILISATEUR, status: "suspended" },
          sessions_revoked: 2,
          audit_event_id: "ne-doit-pas-fuiter",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await deactivatePOST(
      requete(`/api/users/${UUID}/deactivate`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps).toEqual({
      user: { ...UTILISATEUR, status: "suspended" },
      sessions_revoked: 2,
    });
    expect(JSON.stringify(corps)).not.toContain("ne-doit-pas-fuiter");
    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}/deactivate`);
    expect(init.method).toBe("POST");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
  });

  it("relaie l'archivage logique et son compteur", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          user: { ...UTILISATEUR, status: "archived" },
          sessions_revoked: 0,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await archivePOST(
      requete(`/api/users/${UUID}/archive`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({
      user: { ...UTILISATEUR, status: "archived" },
      sessions_revoked: 0,
    });
    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}/archive`);
    expect(init.method).toBe("POST");
  });

  it("relaie 409 LAST_ACTIVE_ADMIN sans purge", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(409, erreurApiJson("LAST_ACTIVE_ADMIN")),
      ),
    );

    const reponse = await deactivatePOST(
      requete(`/api/users/${UUID}/deactivate`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(409);
    expect((await reponse.json()).code).toBe("LAST_ACTIVE_ADMIN");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("refuse un identifiant non UUID sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const desactivation = await deactivatePOST(
      requete("/api/users/x/deactivate", {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      { params: Promise.resolve({ id: "x" }) },
    );
    expect(desactivation.status).toBe(404);
    expect((await desactivation.json()).code).toBe("USER_NOT_FOUND");

    const archivage = await archivePOST(
      requete("/api/users/x/archive", { method: "POST", cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: "x" }) },
    );
    expect(archivage.status).toBe(404);
    expect((await archivage.json()).code).toBe("USER_NOT_FOUND");

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejette une transition sans compteur exploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          200,
          JSON.stringify({ user: UTILISATEUR, sessions_revoked: "deux" }),
        ),
      ),
    );

    const reponse = await archivePOST(
      requete(`/api/users/${UUID}/archive`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
  });
});

describe("BFF — sessions d'un membre", () => {
  it("relaie les sessions assainies sans hachage ni jeton", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          sessions: [
            {
              ...SESSION_MEMBRE,
              token_hash: "ne-doit-pas-fuiter",
              refresh_token_hash: "non-plus",
            },
          ],
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionsGET(
      requete(`/api/users/${UUID}/sessions`, { cookie: COOKIE_ACCES }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    const corps = await reponse.json();
    expect(corps).toEqual({ sessions: [SESSION_MEMBRE] });
    expect(JSON.stringify(corps)).not.toContain("ne-doit-pas-fuiter");
    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}/sessions`);
    expect(init.method).toBe("GET");
  });

  it("refuse un identifiant non UUID sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await sessionsGET(
      requete("/api/users/x/sessions", { cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: "x" }) },
    );

    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("USER_NOT_FOUND");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("ne relaie que le compteur de la révocation des sessions", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({ sessions_revoked: 3, session_ids: ["a", "b", "c"] }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await revokeSessionsPOST(
      requete(`/api/users/${UUID}/sessions/revoke`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({ sessions_revoked: 3 });
    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(
      `http://backend.test/api/v1/users/${UUID}/sessions/revoke`,
    );
    expect(init.method).toBe("POST");
  });

  it("relaie 403 FORBIDDEN quand la révocation n'est pas autorisée", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(403, erreurApiJson("FORBIDDEN"))),
    );

    const reponse = await revokeSessionsPOST(
      requete(`/api/users/${UUID}/sessions/revoke`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(403);
    expect((await reponse.json()).code).toBe("FORBIDDEN");
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const reponse = await revokeSessionsPOST(
      requete(`/api/users/${UUID}/sessions/revoke`, {
        method: "POST",
        cookie: COOKIE_ACCES,
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    verifierPurge(reponse.headers.getSetCookie());
  });
});

describe("BFF — création d'invitation", () => {
  it("relaie une liste blanche de la saisie et retire le jeton brut de la réponse", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        201,
        JSON.stringify({
          invitation: INVITATION_CREEE,
          invitation_token: "jeton-brut-qui-ne-doit-jamais-revenir",
          invitation_email_sent: true,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "  invite@example.rdc  ",
          role_code: "  ENSEIGNANT ",
          expires_in_hours: 48,
          is_owner: true,
          tenant_id: "autre-tenant",
        }),
      }),
    );

    expect(reponse.status).toBe(201);
    const corps = await reponse.json();
    expect(corps).toEqual({
      invitation: INVITATION_CREEE,
      invitation_email_sent: true,
    });
    expect(JSON.stringify(corps)).not.toContain(
      "jeton-brut-qui-ne-doit-jamais-revenir",
    );

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe("http://backend.test/api/v1/invitations");
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "invite@example.rdc",
      role_code: "ENSEIGNANT",
      expires_in_hours: 48,
    });
  });

  it("conserve le drapeau invitation_email_sent à false", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          201,
          JSON.stringify({
            invitation: INVITATION_CREEE,
            invitation_token: "jeton-brut",
            invitation_email_sent: false,
          }),
        ),
      ),
    );

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
        }),
      }),
    );

    expect(reponse.status).toBe(201);
    expect((await reponse.json()).invitation_email_sent).toBe(false);
  });

  it("refuse un corps invalide sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const pasJson = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: "pas-json",
      }),
    );
    expect(pasJson.status).toBe(400);
    expect((await pasJson.json()).code).toBe("VALIDATION_ERROR");

    const sansRole = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({ email: "invite@example.rdc" }),
      }),
    );
    expect(sansRole.status).toBe(400);
    expect((await sansRole.json()).code).toBe("VALIDATION_ERROR");

    const dureeInvalide = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
          expires_in_hours: "72",
        }),
      }),
    );
    expect(dureeInvalide.status).toBe(400);
    expect((await dureeInvalide.json()).code).toBe("VALIDATION_ERROR");

    const tropVolumineux = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
          bourrage: "x".repeat(33_000),
        }),
      }),
    );
    expect(tropVolumineux.status).toBe(413);
    expect((await tropVolumineux.json()).code).toBe("VALIDATION_ERROR");

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
        }),
      }),
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie 422 VALIDATION_ERROR de l'API", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(422, erreurApiJson("VALIDATION_ERROR", "Rôle inconnu.")),
      ),
    );

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "INCONNU",
        }),
      }),
    );

    expect(reponse.status).toBe(422);
    expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
  });

  it("traduit une panne amont en 503 avec le message des invitations", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(503, "amont saturé")),
    );

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
        }),
      }),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_INVITATION_INDISPONIBLE);
  });

  it("rejette une réponse 201 sans invitation exploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        reponseApi(
          201,
          JSON.stringify({
            invitation_token: "jeton-brut",
            invitation_email_sent: true,
          }),
        ),
      ),
    );

    const reponse = await invitationsPOST(
      requete("/api/invitations", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          email: "invite@example.rdc",
          role_code: "ENSEIGNANT",
        }),
      }),
    );

    expect(reponse.status).toBe(502);
    expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
  });
});

/* -------------------------------------------------------------------------- */
/* Rôles attribués aux membres (US-03-06, UX-IAM-06)                          */
/* -------------------------------------------------------------------------- */

const ASSIGNMENT_ID = "0195f000-0000-7000-8000-000000000060";

const ROLE_LIEN_DIRECTEUR = {
  id: ASSIGNMENT_ID,
  kind: "system",
  role_code: "DIRECTEUR",
  role_name: "Directeur",
  custom_role_id: null,
  secondary_only: false,
  active: true,
  scope: "tenant",
  scopes: [],
  permissions: ["audit.read"],
  assigned_by: "0195f000-0000-7000-8000-000000000011",
  assigned_at: "2026-12-20T10:00:00Z",
};

const ROLE_LIEN_BIBLIO_RESTREINT = {
  id: "0195f000-0000-7000-8000-000000000061",
  kind: "custom",
  role_code: "BIBLIO_AIDE",
  role_name: "Aide bibliothèque",
  custom_role_id: "0195f000-0000-7000-8000-000000000050",
  secondary_only: false,
  active: true,
  scope: "restricted",
  scopes: [{ type: "grade", id: null }],
  permissions: ["library.read"],
  assigned_by: "0195f000-0000-7000-8000-000000000011",
  assigned_at: "2026-12-21T10:00:00Z",
};

const ROLES_MEMBRE_REPONSE = {
  user_id: UUID,
  membership_id: UTILISATEUR.membership_id,
  is_owner: false,
  roles: [ROLE_LIEN_DIRECTEUR, ROLE_LIEN_BIBLIO_RESTREINT],
};

function corpsSansCookie(): string {
  return JSON.stringify({ role_code: "DIRECTEUR" });
}

function requeteRoles(
  options: {
    method?: string;
    corps?: string;
    cookie?: string;
  } = {},
): Request {
  return requete(
    options.method === "DELETE"
      ? `/api/users/${UUID}/roles/${ASSIGNMENT_ID}`
      : `/api/users/${UUID}/roles`,
    options,
  );
}

describe("BFF — rôles attribués à un membre", () => {
  it("relaie les rôles assainis avec l'en-tête Bearer du cookie", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          ...ROLES_MEMBRE_REPONSE,
          total: 2,
          roles: [
            { ...ROLE_LIEN_DIRECTEUR, tenant_id: "ne-doit-pas-fuiter" },
            { ...ROLE_LIEN_BIBLIO_RESTREINT, notes_internes: "non-plus" },
          ],
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userRolesGET(
      requeteRoles({ cookie: `autre=1; ${COOKIE_ACCES}` }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual(ROLES_MEMBRE_REPONSE);
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("ne-doit-pas-fuiter");
    expect(texte).not.toContain("non-plus");
    expect(texte).not.toContain("total");

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}/roles`);
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes.Accept).toBe("application/json");
  });

  it("refuse un identifiant utilisateur non UUID sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const lecture = await userRolesGET(
      requete("/api/users/x/roles", { cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: "x" }) },
    );
    expect(lecture.status).toBe(404);
    const corpsLecture = await lecture.json();
    expect(corpsLecture.code).toBe("USER_NOT_FOUND");
    expect(corpsLecture.message).toBe(MESSAGE_UTILISATEUR_INTROUVABLE);

    const attribution = await userRolesPOST(
      requete("/api/users/x/roles", {
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: corpsSansCookie(),
      }),
      { params: Promise.resolve({ id: "x" }) },
    );
    expect(attribution.status).toBe(404);
    expect((await attribution.json()).code).toBe("USER_NOT_FOUND");

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejette en 502 une attribution portant un rôle SaaS réservé ou une permission saas.*", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(
          200,
          JSON.stringify({
            ...ROLES_MEMBRE_REPONSE,
            roles: [
              { ...ROLE_LIEN_DIRECTEUR, permissions: ["saas.billing.read"] },
            ],
          }),
        ),
      )
      .mockResolvedValueOnce(
        reponseApi(
          200,
          JSON.stringify({
            ...ROLES_MEMBRE_REPONSE,
            roles: [{ ...ROLE_LIEN_DIRECTEUR, role_code: "SUPER_ADMIN" }],
          }),
        ),
      );
    vi.stubGlobal("fetch", fetchMock);

    const permissionSaas = await userRolesGET(
      requeteRoles({ cookie: COOKIE_ACCES }),
      CONTEXTE,
    );
    expect(permissionSaas.status).toBe(502);
    expect((await permissionSaas.json()).code).toBe("INTERNAL_ERROR");

    const roleReserve = await userRolesGET(
      requeteRoles({ cookie: COOKIE_ACCES }),
      CONTEXTE,
    );
    expect(roleReserve.status).toBe(502);
    expect((await roleReserve.json()).code).toBe("INTERNAL_ERROR");
  });

  it("refuse l'attribution sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userRolesPOST(
      requeteRoles({ method: "POST", corps: corpsSansCookie() }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie l'attribution avec liste blanche de la saisie et nettoyage des espaces", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        201,
        JSON.stringify({
          assignment: {
            ...ROLE_LIEN_BIBLIO_RESTREINT,
            metadata_interne: "ne-doit-pas-fuiter",
          },
          audit_event_id: "secret-audit-id",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          role_code: "  SURVEILLANT  ",
          scopes: [
            { type: "grade", id: null },
            {
              type: "class",
              id: " 0195f000-0000-7000-8000-000000000070 ",
            },
            { type: "school", id: "  " },
          ],
          is_owner: true,
          tenant_id: "autre-etablissement",
        }),
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(201);
    const corps = await reponse.json();
    expect(corps).toEqual({ assignment: ROLE_LIEN_BIBLIO_RESTREINT });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("ne-doit-pas-fuiter");
    expect(texte).not.toContain("secret-audit-id");

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(`http://backend.test/api/v1/users/${UUID}/roles`);
    expect(init.method).toBe("POST");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(init.body))).toEqual({
      role_code: "SURVEILLANT",
      scopes: [
        { type: "grade", id: null },
        { type: "class", id: "0195f000-0000-7000-8000-000000000070" },
        { type: "school", id: null },
      ],
    });
  });

  it("relaie custom_role_id sans clé scopes quand la portée est absente", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        201,
        JSON.stringify({ assignment: ROLE_LIEN_BIBLIO_RESTREINT }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: JSON.stringify({
          custom_role_id: " 0195f000-0000-7000-8000-000000000050 ",
          role_code: "   ",
        }),
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(201);
    const { init } = entetesAppel(fetchMock);
    expect(JSON.parse(String(init.body))).toEqual({
      custom_role_id: "0195f000-0000-7000-8000-000000000050",
    });
  });

  it("refuse les saisies d'attribution invalides sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const cas: Array<{ corps: string; status: number }> = [
      { corps: "pas-json", status: 400 },
      { corps: "[]", status: 400 },
      { corps: JSON.stringify({}), status: 400 },
      { corps: JSON.stringify({ scopes: [] }), status: 400 },
      {
        corps: JSON.stringify({
          role_code: "DIRECTEUR",
          custom_role_id: ASSIGNMENT_ID,
        }),
        status: 400,
      },
      {
        corps: JSON.stringify({ role_code: 12 }),
        status: 400,
      },
      {
        corps: JSON.stringify({ custom_role_id: "pas-un-uuid" }),
        status: 400,
      },
      {
        corps: JSON.stringify({ role_code: "DIRECTEUR", scopes: "grade" }),
        status: 400,
      },
      {
        corps: JSON.stringify({
          role_code: "DIRECTEUR",
          scopes: [{ type: "inconnu", id: null }],
        }),
        status: 400,
      },
      {
        corps: JSON.stringify({
          role_code: "DIRECTEUR",
          scopes: [{ type: "grade", id: "pas-un-uuid" }],
        }),
        status: 400,
      },
      {
        corps: JSON.stringify({
          role_code: "DIRECTEUR",
          scopes: [{ type: "grade", id: null, extra: true }],
        }),
        status: 400,
      },
      {
        corps: JSON.stringify({
          role_code: "DIRECTEUR",
          bourrage: "x".repeat(16_500),
        }),
        status: 413,
      },
    ];

    for (const { corps, status } of cas) {
      const reponse = await userRolesPOST(
        requeteRoles({ method: "POST", cookie: COOKIE_ACCES, corps }),
        CONTEXTE,
      );
      expect(reponse.status).toBe(status);
      expect((await reponse.json()).code).toBe("VALIDATION_ERROR");
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie les refus métier (escalade, rôle non applicable, déjà attribué)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(403, erreurApiJson("PRIVILEGE_ESCALATION")),
      )
      .mockResolvedValueOnce(
        reponseApi(422, erreurApiJson("ROLE_NOT_APPLICABLE")),
      )
      .mockResolvedValueOnce(
        reponseApi(409, erreurApiJson("ROLE_ALREADY_ASSIGNED")),
      );
    vi.stubGlobal("fetch", fetchMock);

    const attendus: Array<[number, string]> = [
      [403, "PRIVILEGE_ESCALATION"],
      [422, "ROLE_NOT_APPLICABLE"],
      [409, "ROLE_ALREADY_ASSIGNED"],
    ];
    for (const [status, code] of attendus) {
      const reponse = await userRolesPOST(
        requeteRoles({
          method: "POST",
          cookie: COOKIE_ACCES,
          corps: corpsSansCookie(),
        }),
        CONTEXTE,
      );
      expect(reponse.status).toBe(status);
      expect((await reponse.json()).code).toBe(code);
      expect(reponse.headers.getSetCookie()).toEqual([]);
    }
  });

  it("traduit une panne amont de l'attribution en 503 générique", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(500, "pool saturé: secret")),
    );

    const reponse = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: corpsSansCookie(),
      }),
      CONTEXTE,
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_ROLES_MEMBRE_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("pool saturé");
  });

  it("rejette une attribution 201 sans assignment exploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(201, JSON.stringify({ audit_event_id: "secret" })),
      )
      .mockResolvedValueOnce(
        reponseApi(
          201,
          JSON.stringify({
            assignment: {
              ...ROLE_LIEN_BIBLIO_RESTREINT,
              scope: "tenant",
              scopes: [{ type: "grade", id: null }],
            },
          }),
        ),
      );
    vi.stubGlobal("fetch", fetchMock);

    const absence = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: corpsSansCookie(),
      }),
      CONTEXTE,
    );
    expect(absence.status).toBe(502);
    expect((await absence.json()).code).toBe("INTERNAL_ERROR");

    const porteeIncoherente = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: corpsSansCookie(),
      }),
      CONTEXTE,
    );
    expect(porteeIncoherente.status).toBe(502);
    expect((await porteeIncoherente.json()).code).toBe("INTERNAL_ERROR");
  });

  it("relaie le retrait en 204 sans corps, avec Bearer et Cache-Control no-store", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(reponseApi(204, ""));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await userRoleDELETE(
      requeteRoles({ method: "DELETE", cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: UUID, assignmentId: ASSIGNMENT_ID }) },
    );

    expect(reponse.status).toBe(204);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.text()).toBe("");

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe(
      `http://backend.test/api/v1/users/${UUID}/roles/${ASSIGNMENT_ID}`,
    );
    expect(init.method).toBe("DELETE");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
  });

  it("refuse les identifiants non UUID du retrait sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const utilisateurInvalide = await userRoleDELETE(
      requete("/api/users/x/roles/0195f000-0000-7000-8000-000000000060", {
        method: "DELETE",
        cookie: COOKIE_ACCES,
      }),
      {
        params: Promise.resolve({
          id: "x",
          assignmentId: ASSIGNMENT_ID,
        }),
      },
    );
    expect(utilisateurInvalide.status).toBe(404);
    expect((await utilisateurInvalide.json()).code).toBe("USER_NOT_FOUND");

    const attributionInvalide = await userRoleDELETE(
      requete(`/api/users/${UUID}/roles/x`, {
        method: "DELETE",
        cookie: COOKIE_ACCES,
      }),
      { params: Promise.resolve({ id: UUID, assignmentId: "x" }) },
    );
    expect(attributionInvalide.status).toBe(404);
    const corpsAttribution = await attributionInvalide.json();
    expect(corpsAttribution.code).toBe("ASSIGNMENT_NOT_FOUND");
    expect(corpsAttribution.message).toBe(MESSAGE_ATTRIBUTION_ROLE_INTROUVABLE);

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("relaie 404 ASSIGNMENT_NOT_FOUND et traduit une panne du retrait en 503", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        reponseApi(404, erreurApiJson("ASSIGNMENT_NOT_FOUND")),
      )
      .mockResolvedValueOnce(reponseApi(502, "amont indisponible: secret"));
    vi.stubGlobal("fetch", fetchMock);

    const introuvable = await userRoleDELETE(
      requeteRoles({ method: "DELETE", cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: UUID, assignmentId: ASSIGNMENT_ID }) },
    );
    expect(introuvable.status).toBe(404);
    expect((await introuvable.json()).code).toBe("ASSIGNMENT_NOT_FOUND");

    const panne = await userRoleDELETE(
      requeteRoles({ method: "DELETE", cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: UUID, assignmentId: ASSIGNMENT_ID }) },
    );
    expect(panne.status).toBe(503);
    const corpsPanne = await panne.json();
    expect(corpsPanne.code).toBe("SERVICE_UNAVAILABLE");
    expect(corpsPanne.message).toBe(MESSAGE_ROLES_MEMBRE_INDISPONIBLE);
    expect(JSON.stringify(corpsPanne)).not.toContain("secret");
  });

  it("purge les cookies quand l'API répond 401 sur la lecture, l'attribution ou le retrait", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockImplementation(async () => reponseApi(401, CORPS_ERREUR_SESSION)),
    );

    const lecture = await userRolesGET(
      requeteRoles({ cookie: COOKIE_ACCES }),
      CONTEXTE,
    );
    expect(lecture.status).toBe(401);
    expect((await lecture.json()).code).toBe("SESSION_INVALID");
    verifierPurge(lecture.headers.getSetCookie());

    const attribution = await userRolesPOST(
      requeteRoles({
        method: "POST",
        cookie: COOKIE_ACCES,
        corps: corpsSansCookie(),
      }),
      CONTEXTE,
    );
    expect(attribution.status).toBe(401);
    expect((await attribution.json()).code).toBe("SESSION_INVALID");
    verifierPurge(attribution.headers.getSetCookie());

    const retrait = await userRoleDELETE(
      requeteRoles({ method: "DELETE", cookie: COOKIE_ACCES }),
      { params: Promise.resolve({ id: UUID, assignmentId: ASSIGNMENT_ID }) },
    );
    expect(retrait.status).toBe(401);
    expect((await retrait.json()).code).toBe("SESSION_INVALID");
    verifierPurge(retrait.headers.getSetCookie());
  });

  it("relaie 403 FORBIDDEN en lecture et rejette une enveloppe de rôles inexploitable en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN")))
      .mockResolvedValueOnce(
        reponseApi(200, JSON.stringify({ user_id: UUID, roles: "aucun" })),
      );
    vi.stubGlobal("fetch", fetchMock);

    const interdit = await userRolesGET(
      requeteRoles({ cookie: COOKIE_ACCES }),
      CONTEXTE,
    );
    expect(interdit.status).toBe(403);
    expect((await interdit.json()).code).toBe("FORBIDDEN");

    const inexploitable = await userRolesGET(
      requeteRoles({ cookie: COOKIE_ACCES }),
      CONTEXTE,
    );
    expect(inexploitable.status).toBe(502);
    expect((await inexploitable.json()).code).toBe("INTERNAL_ERROR");
  });
});

describe("BFF — confirmation d'identité des rôles sensibles", () => {
  const STEP_UP = "saas_stepup=preuve-recente";
  const appels = [
    {
      nom: "attribution",
      appeler: (cookie: string) =>
        userRolesPOST(
          requete(`/api/users/${UUID}/roles`, {
            method: "POST",
            corps: JSON.stringify({ role_code: "COMPTABLE" }),
            cookie,
          }),
          CONTEXTE,
        ),
    },
    {
      nom: "invitation",
      appeler: (cookie: string) =>
        invitationsPOST(
          requete("/api/invitations", {
            method: "POST",
            corps: JSON.stringify({
              email: "invite@example.rdc",
              role_code: "COMPTABLE",
            }),
            cookie,
          }),
        ),
    },
  ];

  it.each(appels)(
    "$nom : transmet la preuve et relaie la demande sans fermer la session",
    async ({ appeler }) => {
      const fetchMock = vi
        .fn()
        .mockResolvedValue(reponseApi(401, erreurApiJson("STEP_UP_REQUIRED")));
      vi.stubGlobal("fetch", fetchMock);

      const reponse = await appeler(`${COOKIE_ACCES}; ${STEP_UP}`);
      expect(reponse.status).toBe(401);
      expect(((await reponse.json()) as { code: string }).code).toBe(
        "STEP_UP_REQUIRED",
      );
      expect(reponse.headers.getSetCookie()).toEqual([]);
      expect(
        new Headers(entetesAppel(fetchMock).init.headers).get("X-Step-Up-Token"),
      ).toBe("preuve-recente");

      await appeler(COOKIE_ACCES);
      const [, sansPreuve] = fetchMock.mock.calls[1] as [string, RequestInit];
      expect(new Headers(sansPreuve.headers).has("X-Step-Up-Token")).toBe(false);
    },
  );
});
