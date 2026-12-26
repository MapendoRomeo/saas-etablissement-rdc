import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as changerPOST } from "@/app/api/auth/change-password/route";
import { POST as confirmPOST } from "@/app/api/auth/mfa/confirm/route";
import { POST as enrollPOST } from "@/app/api/auth/mfa/enroll/route";
import { POST as codesPOST } from "@/app/api/auth/mfa/recovery-codes/route";
import { POST as lienPOST } from "@/app/api/auth/mfa/replacement/route";
import { POST as envoiPOST } from "@/app/api/users/[id]/password-reset/route";

/**
 * Relais de la sécurité d'un compte : mot de passe changé, codes de secours
 * renouvelés, second facteur remplacé, lien envoyé à un membre. Seuls les champs
 * attendus passent, dans un sens comme dans l'autre, et une identité à confirmer
 * n'éteint jamais la session.
 */

const MEMBRE = "0195f000-0000-7000-8000-000000000010";
const SESSION = "saas_access=jeton-acces";
const CONFIRMEE = `${SESSION}; saas_stepup=jeton-confirmation`;
const CODES = Array.from({ length: 10 }, (_, rang) => `AAAA${rang}-BBBB${rang}`);
const SAISIE = { current_password: "AncienFleuve2026", new_password: "NouveauFleuve2026" };

function appelerRelais(
  POST: (requete: Request) => Promise<Response>,
  corps: unknown,
  cookie?: string,
): Promise<Response> {
  return POST(
    new Request("http://localhost:3000/api", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(cookie ? { Cookie: cookie } : {}),
      },
      body: typeof corps === "string" ? corps : JSON.stringify(corps),
    }),
  );
}

function simuler(statut: number, corps: unknown, entetes: Record<string, string> = {}) {
  const appels = vi.fn<(url: string, init: RequestInit) => Promise<Response>>(
    async () => new Response(JSON.stringify(corps), { status: statut, headers: entetes }),
  );
  vi.stubGlobal("fetch", appels);
  return () => {
    const [url, init] = appels.mock.calls[0]!;
    return {
      chemin: new URL(url).pathname,
      entetes: new Headers(init.headers),
      corps: init.body === undefined ? undefined : JSON.parse(String(init.body)),
      nombre: appels.mock.calls.length,
    };
  };
}

const envoyer = (requete: Request) =>
  envoiPOST(requete, { params: Promise.resolve({ id: MEMBRE }) });

afterEach(() => vi.unstubAllGlobals());

describe("BFF — sécurité du compte", () => {
  it.each([
    {
      nom: "changer son mot de passe",
      POST: changerPOST,
      saisie: { ...SAISIE, user_id: "autre" },
      relaye: SAISIE,
      chemin: "/api/v1/auth/change-password",
      statut: 200,
      reponse: { changed: true, sessions_revoked: 2, interne: "x" },
      rendu: { changed: true, sessions_revoked: 2 },
    },
    {
      nom: "renouveler ses codes de secours",
      POST: codesPOST,
      saisie: {},
      relaye: undefined,
      chemin: "/api/v1/auth/mfa/recovery-codes",
      statut: 200,
      reponse: { recovery_codes: CODES, interne: "x" },
      rendu: { recovery_codes: CODES },
    },
    {
      nom: "envoyer un lien à un membre",
      POST: envoyer,
      saisie: {},
      relaye: undefined,
      chemin: `/api/v1/users/${MEMBRE}/password-reset`,
      statut: 201,
      reponse: { email_sent: true, reset_token: "jeton-du-lien" },
      rendu: { email_sent: true },
    },
  ])("$nom : la session et l'identité confirmée, puis le strict résultat", async (cas) => {
    const appel = simuler(cas.statut, cas.reponse);
    const reponse = await appelerRelais(cas.POST, cas.saisie, CONFIRMEE);
    expect(reponse.status).toBe(cas.statut);
    expect(await reponse.json()).toEqual(cas.rendu);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const { chemin, entetes, corps } = appel();
    expect(chemin).toBe(cas.chemin);
    expect(entetes.get("Authorization")).toBe("Bearer jeton-acces");
    expect(entetes.get("X-Step-Up-Token")).toBe("jeton-confirmation");
    expect(corps).toEqual(cas.relaye);
  });

  it.each([
    ["changer son mot de passe", changerPOST],
    ["renouveler ses codes de secours", codesPOST],
    ["envoyer un lien à un membre", envoyer],
  ])("%s : une identité à confirmer laisse la session ouverte", async (_nom, POST) => {
    const refus = { code: "STEP_UP_REQUIRED", message: "À confirmer.", details: [] };
    simuler(401, refus);
    const reponse = await appelerRelais(POST, SAISIE, SESSION);
    expect(reponse.status).toBe(401);
    expect(await reponse.json()).toEqual(refus);
    expect(reponse.headers.getSetCookie()).toEqual([]);

    const appels = vi.fn();
    vi.stubGlobal("fetch", appels);
    const sansSession = await appelerRelais(POST, SAISIE);
    expect(sansSession.status).toBe(401);
    expect(await sansSession.json()).toMatchObject({ code: "SESSION_INVALID" });
    expect(appels).not.toHaveBeenCalled();
  });

  it("rend l'attente et les erreurs d'un changement de mot de passe telles quelles", async () => {
    simuler(429, { code: "TOO_MANY_ATTEMPTS" }, { "Retry-After": "30" });
    const attente = await appelerRelais(changerPOST, SAISIE, SESSION);
    expect(attente.status).toBe(429);
    expect(attente.headers.get("Retry-After")).toBe("30");
    simuler(422, { code: "CURRENT_PASSWORD_INVALID" });
    const faux = await appelerRelais(changerPOST, SAISIE, SESSION);
    expect(faux.status).toBe(422);
    expect(faux.headers.getSetCookie()).toEqual([]);
  });

  it.each([
    ["changer son mot de passe", changerPOST, { current_password: "seul" }],
    ["changer son mot de passe", changerPOST, "pas du JSON"],
    ["ouvrir le lien du support", lienPOST, { token: "seul" }],
    ["ouvrir le lien du support", lienPOST, "null"],
  ])("%s : une saisie incomplète n'atteint pas l'API", async (_nom, POST, corps) => {
    const appels = vi.fn();
    vi.stubGlobal("fetch", appels);
    const reponse = await appelerRelais(POST, corps, SESSION);
    expect(reponse.status).toBe(400);
    expect(appels).not.toHaveBeenCalled();
  });

  it("ouvre le lien du support sans session ni cookie", async () => {
    const ticket = {
      mfa_enrollment_required: true,
      mfa_enrollment_ticket: "ticket-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: "direction@ecole.test",
    };
    const appel = simuler(200, { ...ticket, interne: "x" });
    const saisie = { token: "jeton-du-lien", password: "AncienFleuve2026" };
    const reponse = await appelerRelais(lienPOST, { ...saisie, autre: 1 }, SESSION);
    expect(await reponse.json()).toEqual(ticket);
    expect(reponse.headers.getSetCookie()).toEqual([]);
    const { chemin, entetes, corps } = appel();
    expect(chemin).toBe("/api/v1/auth/mfa/replacement");
    expect(entetes.has("Authorization")).toBe(false);
    expect(corps).toEqual(saisie);
  });

  it.each([
    ["préparer", enrollPOST, {}],
    ["confirmer", confirmPOST, { code: "123456" }],
  ])("%s un remplacement ne se demande que par un « oui » explicite", async (_nom, POST, corps) => {
    for (const [replace, relaye] of [
      [true, { ...corps, replace: true }],
      ["true", corps],
    ] as const) {
      const appel = simuler(200, {});
      await appelerRelais(POST, { ...corps, replace }, CONFIRMEE);
      expect(appel().corps).toEqual(relaye);
    }
  });

  it("n'appelle pas l'API pour un membre qui n'est pas un identifiant", async () => {
    const appels = vi.fn();
    vi.stubGlobal("fetch", appels);
    const reponse = await envoiPOST(
      new Request("http://localhost:3000/api", { method: "POST", headers: { Cookie: SESSION } }),
      { params: Promise.resolve({ id: "../autre" }) },
    );
    expect(reponse.status).toBe(404);
    expect(appels).not.toHaveBeenCalled();
  });
});
