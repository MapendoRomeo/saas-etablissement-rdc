// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GET as auditGET } from "@/app/api/audit/route";
import { GET as mfaGET } from "@/app/api/auth/mfa/route";
import { GET as sessionsGET } from "@/app/api/auth/sessions/route";
import { POST as confirmationPOST } from "@/app/api/auth/step-up/route";
import { GET as rolesGET } from "@/app/api/roles/route";
import { GET as utilisateursGET } from "@/app/api/users/route";

/**
 * Le cookie d'accès disparaît après quinze minutes. Les relais dédiés doivent
 * alors prolonger la session, comme le relais générique, au lieu de renvoyer
 * l'utilisateur à la connexion au milieu de son travail.
 */

const RELAIS = [
  [
    "utilisateurs",
    utilisateursGET,
    "/api/users",
    { items: [], page: 1, page_size: 20, total: 0 },
  ],
  ["rôles", rolesGET, "/api/roles", { roles: [] }],
  ["sessions", sessionsGET, "/api/auth/sessions", { sessions: [] }],
  [
    "second facteur",
    mfaGET,
    "/api/auth/mfa",
    { mfa_enabled: true, mfa_required: true, recovery_codes_remaining: 9 },
  ],
  [
    "audit",
    auditGET,
    "/api/audit",
    {
      events: [],
      pagination: { page: 1, page_size: 20, total: 0, total_pages: 0 },
    },
  ],
] as const;

const requete = (chemin: string, cookie: string) =>
  new Request(`http://localhost:3000${chemin}`, { headers: { cookie } });

const json = (corps: unknown, status = 200) =>
  new Response(JSON.stringify(corps), { status });

const JETONS = {
  access_token: "acces-neuf",
  refresh_token: "rafraichissement-neuf",
  expires_in: 900,
  refresh_expires_in: 2_592_000,
};

let appels: string[];

function installerApi(
  donnees: unknown,
  rafraichissement = () => json(JETONS),
  statut = 200,
) {
  appels = [];
  vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
    const chemin = new URL(url).pathname;
    if (chemin.endsWith("/auth/refresh")) {
      appels.push("prolongation");
      return rafraichissement();
    }
    appels.push(new Headers(init.headers).get("Authorization") ?? "anonyme");
    return json(donnees, statut);
  });
}

beforeEach(() => vi.stubEnv("API_URL", "http://api.test"));
afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe.each(RELAIS)("relais %s", (_nom, relais, chemin, donnees) => {
  it("prolonge une session dont l'accès a expiré", async () => {
    installerApi(donnees);
    const reponse = await relais(requete(chemin, "saas_refresh=r-1"));
    expect(reponse.status).toBe(200);
    expect(appels).toEqual(["prolongation", "Bearer acces-neuf"]);
    const cookies = reponse.headers.getSetCookie();
    expect(cookies[0]).toContain("saas_access=acces-neuf");
    expect(cookies[1]).toContain("saas_refresh=rafraichissement-neuf");
    expect(await reponse.text()).not.toContain("acces-neuf");
  });

  it("purge la session si la prolongation est refusée", async () => {
    installerApi(donnees, () => json({ code: "SESSION_INVALID" }, 401));
    const reponse = await relais(requete(chemin, "saas_refresh=r-1"));
    expect(reponse.status).toBe(401);
    expect(appels).toEqual(["prolongation"]);
    for (const cookie of reponse.headers.getSetCookie()) {
      expect(cookie).toContain("Max-Age=0");
    }
  });

  it.each([
    ["est en panne", 503],
    ["limite le débit", 429],
  ])("garde la session si l'API %s", async (_cas, statut) => {
    installerApi(donnees, () => json({ code: "REFUS" }, statut));
    const reponse = await relais(requete(chemin, "saas_refresh=r-1"));
    expect(reponse.status).toBe(503);
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("n'ajoute aucun échange quand l'accès est présent", async () => {
    installerApi(donnees);
    const reponse = await relais(
      requete(chemin, "saas_access=a-1; saas_refresh=r-1"),
    );
    expect(reponse.status).toBe(200);
    expect(appels).toEqual(["Bearer a-1"]);
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });
});

it("garde la session prolongée quand le mot de passe de confirmation est refusé", async () => {
  installerApi({ code: "STEP_UP_FAILED" }, undefined, 401);
  const reponse = await confirmationPOST(
    new Request("http://localhost:3000/api/auth/step-up", {
      method: "POST",
      headers: { cookie: "saas_refresh=r-confirmation" },
      body: JSON.stringify({ password: "faux" }),
    }),
  );
  expect(reponse.status).toBe(401);
  expect((await reponse.json()).code).toBe("STEP_UP_FAILED");
  expect(appels).toEqual(["prolongation", "Bearer acces-neuf"]);
  const cookies = reponse.headers.getSetCookie();
  expect(cookies[0]).toContain("saas_access=acces-neuf");
  expect(cookies[1]).toContain("saas_refresh=rafraichissement-neuf");
});
