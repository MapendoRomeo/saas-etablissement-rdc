import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as usersGET } from "@/app/api/users/route";
import { GET as userGET } from "@/app/api/users/[id]/route";
import { POST as deactivatePOST } from "@/app/api/users/[id]/deactivate/route";
import { POST as archivePOST } from "@/app/api/users/[id]/archive/route";
import { GET as sessionsGET } from "@/app/api/users/[id]/sessions/route";
import { POST as revokeSessionsPOST } from "@/app/api/users/[id]/sessions/revoke/route";
import { POST as invitationsPOST } from "@/app/api/invitations/route";
import {
  MESSAGE_INVITATION_INDISPONIBLE,
  MESSAGE_UTILISATEURS_INDISPONIBLE,
  MESSAGE_UTILISATEUR_INTROUVABLE,
} from "@/lib/auth/bff-utilisateurs";

/**
 * Relais BFF du cycle de vie des utilisateurs (US-03-05, FR-IAM-001,
 * FR-IAM-011, FR-IAM-013, FR-IAM-015, UX-IAM-01/02/03) : liste assainie des
 * membres et invitations en attente, fiche, désactivation, archivage logique,
 * sessions d'un membre et révocation, création d'invitation avec liste blanche
 * de la saisie et suppression du jeton brut. En-tête `Authorization: Bearer`
 * issu du cookie `HttpOnly`, refus sans cookie ou avec identifiant non UUID
 * sans appel API, purge sur `401`, pannes amont traduites génériquement et
 * erreurs métier relayées telles quelles. Aucune donnée réelle.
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
  it("relaie la liste assainie (membres et invitations sans jeton)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          users: [
            {
              ...UTILISATEUR,
              password_hash: "ne-doit-pas-fuiter",
              tenant_id: "champ-interne",
            },
          ],
          invitations: [
            {
              ...INVITATION_EN_ATTENTE,
              token_hash: "ne-doit-pas-fuiter-non-plus",
            },
          ],
          total: 2,
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await usersGET(
      requete("/api/users", { cookie: `autre=1; ${COOKIE_ACCES}` }),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({
      users: [UTILISATEUR],
      invitations: [INVITATION_EN_ATTENTE],
    });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("ne-doit-pas-fuiter");
    expect(texte).not.toContain("total");
    expect(texte).not.toContain("champ-interne");

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe("http://backend.test/api/v1/users");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
    expect(entetes.Accept).toBe("application/json");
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
          reponseApi(200, JSON.stringify({ users: [{ id: UUID }], invitations: [] })),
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
          bourrage: "x".repeat(8_500),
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
