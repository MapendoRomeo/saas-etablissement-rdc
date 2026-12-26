import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DELETE as annulerInvitation } from "@/app/api/invitations/[id]/route";
import { POST as renvoyerInvitation } from "@/app/api/invitations/[id]/resend/route";
import { GET as invitations, POST as inviter } from "@/app/api/invitations/route";
import { GET as roles } from "@/app/api/roles/route";
import { GET as sessionCourante } from "@/app/api/auth/session/route";
import { GET as utilisateurs } from "@/app/api/users/route";
import { POST as rouvrir } from "@/app/api/users/[id]/reactivate/route";
import { PUT as changerPortee } from "@/app/api/users/[id]/roles/[assignmentId]/route";
import { DELETE as fermerSession } from "@/app/api/users/[id]/sessions/[sessionId]/route";

/**
 * Relais des gestes ajoutés sur les comptes (US-03-05, US-03-06, UX-IAM-02/03/06,
 * UX-AUTH-02) : liste blanche de la saisie, réponse assainie, identifiants refusés sans
 * appel, refus métier transmis. Données synthétiques.
 */

const ID = "0195f000-0000-7000-8000-000000000010";
const AUTRE = "0195f000-0000-7000-8000-000000000011";
const CLASSE = "0195f000-0000-7000-8000-000000000070";

const MEMBRE = {
  id: ID,
  membership_id: AUTRE,
  email: "membre@example.rdc",
  display_name: null,
  status: "active",
  is_owner: false,
  last_login_at: null,
  joined_at: null,
  invited_by: null,
  created_at: "2026-11-20T10:00:00Z",
  updated_at: "2026-12-01T08:00:00Z",
};
const ATTRIBUTION = {
  id: AUTRE,
  kind: "system",
  role_code: "SURVEILLANT",
  role_name: "Surveillant",
  custom_role_id: null,
  secondary_only: true,
  active: true,
  scope: "restricted",
  scopes: [{ type: "class", id: CLASSE }],
  permissions: ["attendance.read"],
  assigned_by: ID,
  assigned_by_name: "Kabeya Ruth",
  assigned_at: "2026-12-20T10:00:00Z",
  version: 4,
};
const INVITATION = {
  id: ID,
  email: "invite@example.rdc",
  person_name: "Ilunga Paul",
  role_code: "SURVEILLANT",
  role_name: "Surveillant",
  roles: [
    {
      role_code: "SURVEILLANT",
      role_name: "Surveillant",
      scopes: [{ type: "class", id: CLASSE }],
    },
  ],
  expired: true,
  manageable: true,
  expires_at: "2026-12-24T10:00:00Z",
  created_at: "2026-12-21T10:00:00Z",
};

const contexte = <T extends Record<string, string>>(params: T) => ({
  params: Promise.resolve(params),
});

function requete(methode = "GET", corps?: unknown, url = "/api/essai"): Request {
  return new Request(`http://localhost:3000${url}`, {
    method: methode,
    headers: { Cookie: "saas_access=jeton-acces-cookie" },
    body: corps === undefined ? undefined : JSON.stringify(corps),
  });
}

/** Installe la réponse de l'API et rend ce qui lui a été demandé. */
function repondre(statut: number, corps?: unknown) {
  const appels = vi.fn(async () =>
    corps === undefined
      ? new Response(null, { status: statut })
      : new Response(JSON.stringify(corps), { status: statut }),
  );
  vi.stubGlobal("fetch", appels);
  return () => {
    const [url, init] = appels.mock.calls[0] as unknown as [string, RequestInit];
    return {
      appel: `${init.method} ${new URL(url).pathname}${new URL(url).search}`,
      corps: init.body ? JSON.parse(String(init.body)) : undefined,
    };
  };
}

beforeEach(() => vi.stubEnv("API_URL", "http://backend.test"));
afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("BFF — invitations", () => {
  it("transmet les rôles, leur portée et le nom, et rien d'autre", async () => {
    const demande = repondre(201, {
      invitation: { ...INVITATION, status: "pending" },
      invitation_token: "jeton-brut",
      invitation_email_sent: true,
    });
    const reponse = await inviter(
      requete("POST", {
        email: " invite@example.rdc ",
        person_name: " Ilunga Paul ",
        roles: [
          {
            role_code: "SURVEILLANT",
            scopes: [{ type: "class", id: CLASSE }],
            permissions: ["saas.tenant.create"],
          },
        ],
        is_owner: true,
      }),
    );
    expect(reponse.status).toBe(201);
    expect(await reponse.text()).not.toContain("jeton-brut");
    expect(demande()).toEqual({
      appel: "POST /api/v1/invitations",
      corps: {
        email: "invite@example.rdc",
        person_name: "Ilunga Paul",
        roles: [
          { role_code: "SURVEILLANT", scopes: [{ type: "class", id: CLASSE }] },
        ],
      },
    });
  });

  it("refuse une portée mal formée sans appeler l'API", async () => {
    const appels = vi.fn();
    vi.stubGlobal("fetch", appels);
    const reponse = await inviter(
      requete("POST", {
        email: "invite@example.rdc",
        roles: [{ role_code: "SURVEILLANT", scopes: [{ type: "ville" }] }],
      }),
    );
    expect(reponse.status).toBe(400);
    expect(appels).not.toHaveBeenCalled();
  });

  it("relaie la recherche, et rend nom, portée et expiration", async () => {
    const demande = repondre(200, {
      items: [{ ...INVITATION, token_hash: "secret" }],
      page: 1,
      page_size: 20,
      total: 1,
    });
    const reponse = await invitations(
      requete("GET", undefined, "/api/invitations?q=ilunga&page=1"),
    );
    expect(demande().appel).toBe("GET /api/v1/invitations?q=ilunga&page=1");
    expect((await reponse.json()).items).toEqual([INVITATION]);
  });

  it("annule une invitation, et transmet le refus si elle n'attend plus", async () => {
    const demande = repondre(204);
    const reponse = await annulerInvitation(
      requete("DELETE"),
      contexte({ id: ID }),
    );
    expect(reponse.status).toBe(204);
    expect(demande().appel).toBe(`DELETE /api/v1/invitations/${ID}`);

    repondre(404, { code: "INVITATION_NOT_FOUND", message: "…", details: [] });
    const refus = await annulerInvitation(requete("DELETE"), contexte({ id: ID }));
    expect(refus.status).toBe(404);
    expect((await refus.json()).code).toBe("INVITATION_NOT_FOUND");
  });

  it("renvoie à l'adresse corrigée sans jamais rendre le jeton", async () => {
    const demande = repondre(201, {
      invitation: { ...INVITATION, status: "pending" },
      invitation_token: "jeton-brut",
      invitation_email_sent: false,
    });
    const reponse = await renvoyerInvitation(
      requete("POST", { email: " bonne@example.rdc ", role_code: "PROMOTEUR" }),
      contexte({ id: ID }),
    );
    const texte = await reponse.text();
    expect(texte).not.toContain("jeton-brut");
    expect(JSON.parse(texte).invitation_email_sent).toBe(false);
    expect(demande()).toEqual({
      appel: `POST /api/v1/invitations/${ID}/resend`,
      corps: { email: "bonne@example.rdc" },
    });
  });
});

describe("BFF — comptes, rôles et sessions d'un membre", () => {
  it("rouvre un compte avec les attributions gardées", async () => {
    const demande = repondre(200, {
      user: { ...MEMBRE, password_hash: "secret" },
      roles: [ATTRIBUTION],
      roles_removed: ["Comptable"],
    });
    const reponse = await rouvrir(
      requete("POST", { assignment_ids: [AUTRE], owner: "oui", tenant_id: "x" }),
      contexte({ id: ID }),
    );
    expect(await reponse.json()).toEqual({
      user: MEMBRE,
      roles_removed: ["Comptable"],
    });
    // Être propriétaire ne se rend que sur un vrai « oui ».
    expect(demande()).toEqual({
      appel: `POST /api/v1/users/${ID}/reactivate`,
      corps: { assignment_ids: [AUTRE], owner: false },
    });
  });

  it("laisse passer la demande de confirmation d'identité sans fermer la session", async () => {
    repondre(401, { code: "STEP_UP_REQUIRED", message: "…", details: [] });
    const reponse = await rouvrir(
      requete("POST", { assignment_ids: [] }),
      contexte({ id: ID }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("STEP_UP_REQUIRED");
    expect(reponse.headers.get("Set-Cookie")).toBeNull();
  });

  it("change la portée d'un rôle avec sa version, et nomme qui l'a donné", async () => {
    const demande = repondre(200, { assignment: ATTRIBUTION });
    const scopes = [{ type: "class", id: CLASSE }];
    const reponse = await changerPortee(
      requete("PUT", { scopes, version: 3, role_code: "PROMOTEUR" }),
      contexte({ id: ID, assignmentId: AUTRE }),
    );
    expect(reponse.status).toBe(200);
    expect((await reponse.json()).assignment).toEqual(ATTRIBUTION);
    expect(demande()).toEqual({
      appel: `PUT /api/v1/users/${ID}/roles/${AUTRE}`,
      corps: { scopes, version: 3 },
    });
  });

  it("ferme une seule session", async () => {
    const demande = repondre(204);
    const reponse = await fermerSession(
      requete("DELETE"),
      contexte({ id: ID, sessionId: AUTRE }),
    );
    expect(reponse.status).toBe(204);
    expect(demande().appel).toBe(`DELETE /api/v1/users/${ID}/sessions/${AUTRE}`);
  });

  it("refuse tout identifiant qui n'en est pas un, sans appeler l'API", async () => {
    const appels = vi.fn();
    vi.stubGlobal("fetch", appels);
    const faux = "../../platform";
    const saisie = { assignment_ids: [], scopes: [], version: 1 };
    const refus = await Promise.all([
      annulerInvitation(requete("DELETE"), contexte({ id: faux })),
      renvoyerInvitation(requete("POST", {}), contexte({ id: faux })),
      rouvrir(requete("POST", saisie), contexte({ id: faux })),
      changerPortee(
        requete("PUT", saisie),
        contexte({ id: ID, assignmentId: faux }),
      ),
      fermerSession(requete("DELETE"), contexte({ id: ID, sessionId: faux })),
    ]);
    expect(refus.map(({ status }) => status)).toEqual([404, 404, 404, 404, 404]);
    // Et toute saisie incomplète.
    const muettes = await Promise.all([
      rouvrir(requete("POST", { assignment_ids: [faux] }), contexte({ id: ID })),
      rouvrir(requete("POST", {}), contexte({ id: ID })),
      changerPortee(
        requete("PUT", { scopes: [] }),
        contexte({ id: ID, assignmentId: AUTRE }),
      ),
    ]);
    expect(muettes.map(({ status }) => status)).toEqual([400, 400, 400]);
    expect(appels).not.toHaveBeenCalled();
  });

  it("rend les rôles réels des membres et ce qu'il faut savoir d'un rôle", async () => {
    const siens = [
      {
        kind: "system",
        code: "SURVEILLANT",
        name: "Surveillant",
        active: true,
        restricted: true,
      },
    ];
    repondre(200, {
      items: [{ ...MEMBRE, roles: siens }],
      page: 1,
      page_size: 25,
      total: 1,
    });
    const liste = await utilisateurs(requete("GET", undefined, "/api/users"));
    expect((await liste.json()).items[0].roles).toEqual(siens);

    const role = {
      code: "PROMOTEUR",
      name: "Promoteur",
      description: "Direction.",
      secondary_only: false,
      permissions: ["audit.read"],
    };
    repondre(200, {
      roles: [
        { ...role, not_applicable: "École non privée.", scope_required: false },
        {
          ...role,
          code: "DIRECTEUR",
          not_applicable: null,
          suggested_levels: ["primaire"],
        },
      ],
    });
    const catalogue = await roles(requete("GET", undefined, "/api/roles"));
    expect((await catalogue.json()).roles).toEqual([
      { ...role, not_applicable: "École non privée." },
      { ...role, code: "DIRECTEUR", suggested_levels: ["primaire"] },
    ]);
  });

  it("rend, pour choisir son école, le rôle et la dernière ouverture", async () => {
    const ecole = {
      membership_id: AUTRE,
      tenant_id: ID,
      tenant_name: "École Alpha",
    };
    repondre(200, {
      user_id: ID,
      email: MEMBRE.email,
      tenant: ecole,
      memberships: [
        {
          ...ecole,
          roles: ["Directeur"],
          is_owner: false,
          last_opened_at: "2026-12-20T10:00:00Z",
          status: "active",
        },
      ],
    });
    const reponse = await sessionCourante(
      requete("GET", undefined, "/api/auth/session"),
    );
    expect((await reponse.json()).memberships).toEqual([
      {
        ...ecole,
        roles: ["Directeur"],
        last_opened_at: "2026-12-20T10:00:00Z",
      },
    ]);
  });
});
