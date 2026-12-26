// @vitest-environment node
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GET as auditGET } from "@/app/api/audit/route";
import { GET as exportGET } from "@/app/api/audit/export/route";
import { POST as connexionPOST } from "@/app/api/auth/login/route";
import { POST as deconnexionPOST } from "@/app/api/auth/logout/route";
import { GET as mfaGET } from "@/app/api/auth/mfa/route";
import { POST as confirmerPOST } from "@/app/api/auth/mfa/confirm/route";
import { POST as enrolerPOST } from "@/app/api/auth/mfa/enroll/route";
import { POST as secondFacteurPOST } from "@/app/api/auth/mfa/verify/route";
import { POST as prolongerPOST } from "@/app/api/auth/refresh/route";
import { POST as oubliPOST } from "@/app/api/auth/request-password-reset/route";
import { POST as renvoyerPOST } from "@/app/api/auth/resend-verification/route";
import { POST as reinitialiserPOST } from "@/app/api/auth/reset-password/route";
import { POST as choisirPOST } from "@/app/api/auth/select-tenant/route";
import { GET as sessionGET } from "@/app/api/auth/session/route";
import { GET as sessionsGET } from "@/app/api/auth/sessions/route";
import { POST as revoquerPOST } from "@/app/api/auth/sessions/revoke/route";
import { POST as revoquerAutresPOST } from "@/app/api/auth/sessions/revoke-others/route";
import { POST as confirmerIdentitePOST } from "@/app/api/auth/step-up/route";
import { POST as verifierAdressePOST } from "@/app/api/auth/verify-email/route";
import { POST as activerPOST } from "@/app/api/invitations/accept/route";
import { GET as permissionsGET } from "@/app/api/permissions/route";
import { GET as plateformeGET } from "@/app/api/platform/tenants/route";
import { GET as rolesGET } from "@/app/api/roles/route";
import { POST as inscrirePOST } from "@/app/api/school-applications/route";
import { POST as renvoiPOST } from "@/app/api/school-applications/resend/route";
import { GET as utilisateursGET } from "@/app/api/users/route";
import { GET as metierGET } from "@/app/api/v1/[...chemin]/route";

/**
 * L'API limite le débit, tient son journal et liste les appareils d'après
 * l'adresse du visiteur. Le serveur du site la lui transmet à chaque appel :
 * sinon toutes les écoles n'auraient qu'une adresse, la sienne.
 */

const ADRESSE = "203.0.113.7";
const AGENT = "Navigateur de test";

type Relais = (request: Request) => Promise<Response>;

const RELAIS: ReadonlyArray<[string, Relais, Record<string, string>?]> = [
  ["/api/auth/login", connexionPOST, { email: "a@ecole.rdc", password: "x" }],
  ["/api/auth/logout", deconnexionPOST, {}],
  ["/api/auth/mfa", mfaGET],
  ["/api/auth/mfa/enroll", enrolerPOST, { enrollment_ticket: "t" }],
  ["/api/auth/mfa/confirm", confirmerPOST, { enrollment_ticket: "t", code: "1" }],
  ["/api/auth/mfa/verify", secondFacteurPOST, { mfa_ticket: "t", code: "1" }],
  ["/api/auth/refresh", prolongerPOST, {}],
  ["/api/auth/request-password-reset", oubliPOST, { email: "a@ecole.rdc" }],
  ["/api/auth/resend-verification", renvoyerPOST, { email: "a@ecole.rdc" }],
  ["/api/auth/reset-password", reinitialiserPOST, { token: "t", password: "x" }],
  ["/api/auth/select-tenant", choisirPOST, { tenant_id: "e", selection_ticket: "t" }],
  ["/api/auth/session", sessionGET],
  ["/api/auth/sessions", sessionsGET],
  ["/api/auth/sessions/revoke", revoquerPOST, { session_id: "s" }],
  ["/api/auth/sessions/revoke-others", revoquerAutresPOST, {}],
  ["/api/auth/step-up", confirmerIdentitePOST, { password: "x" }],
  ["/api/auth/verify-email", verifierAdressePOST, { token: "t" }],
  ["/api/invitations/accept", activerPOST, { token: "t", password: "x" }],
  ["/api/permissions", permissionsGET],
  ["/api/platform/tenants", plateformeGET],
  ["/api/roles", rolesGET],
  ["/api/school-applications", inscrirePOST, { school_name: "École" }],
  ["/api/school-applications/resend", renvoiPOST, { reference: "K7QM-2XRT" }],
  ["/api/users", utilisateursGET],
  ["/api/audit", auditGET],
  ["/api/audit/export", exportGET],
  ["/api/v1/students", metierGET],
];

let appels: Array<{ url: string; entetes: Headers }>;

function requete(
  chemin: string,
  cookie: string,
  corps?: Record<string, string>,
  entetes: Record<string, string> = {
    "User-Agent": AGENT,
    "X-Forwarded-For": ADRESSE,
  },
): Request {
  return new Request(`http://localhost:3000${chemin}`, {
    method: corps ? "POST" : "GET",
    headers: { cookie, "Content-Type": "application/json", ...entetes },
    body: corps && JSON.stringify(corps),
  });
}

beforeEach(() => {
  appels = [];
  vi.stubEnv("API_URL", "http://api.test");
  vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
    appels.push({ url, entetes: new Headers(init.headers) });
    return Response.json(
      url.endsWith("/auth/refresh")
        ? {
            access_token: "acces-neuf",
            refresh_token: "rafraichissement-neuf",
            expires_in: 900,
            refresh_expires_in: 2_592_000,
          }
        : {},
    );
  });
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("adresse et appareil du visiteur", () => {
  it.each(RELAIS)("accompagnent %s", async (chemin, relais, corps) => {
    await relais(requete(chemin, "saas_access=a; saas_refresh=r", corps));
    expect(appels.length, "l'API est appelée").toBeGreaterThan(0);
    // Accès expiré : la prolongation les porte aussi.
    await relais(requete(chemin, "saas_refresh=r-2", corps));
    for (const { url, entetes } of appels) {
      expect(entetes.get("X-Forwarded-For"), url).toBe(ADRESSE);
      expect(entetes.get("User-Agent"), url).toBe(AGENT);
    }
  });

  it("restent absents quand aucun mandataire ne les donne", async () => {
    await sessionsGET(
      requete("/api/auth/sessions", "saas_access=a", undefined, {
        "X-Real-IP": ADRESSE,
      }),
    );
    expect([...appels[0]!.entetes.keys()].sort()).toEqual([
      "accept",
      "authorization",
    ]);
  });

  it("passent par une seule fonction d'appel", () => {
    const racine = path.resolve(process.cwd(), "src");
    const directs = ["app/api", "lib/auth"].flatMap((dossier) =>
      readdirSync(path.join(racine, dossier), {
        recursive: true,
        encoding: "utf8",
      })
        .filter((nom) => nom.endsWith(".ts"))
        .map((nom) => path.join(dossier, nom))
        .filter((nom) =>
          /\bfetch\(/.test(readFileSync(path.join(racine, nom), "utf8")),
        ),
    );
    expect(directs).toEqual([path.join("lib/auth", "appel-api.ts")]);
  });
});
