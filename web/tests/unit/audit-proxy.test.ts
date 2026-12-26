import { afterEach, describe, expect, it, vi } from "vitest";
import { GET as auditGET } from "@/app/api/audit/route";
import { GET as auditExportGET } from "@/app/api/audit/export/route";
import {
  ENTETE_CSV_AUDIT,
  MESSAGE_AUDIT_INDISPONIBLE,
  MESSAGE_EXPORT_AUDIT_INDISPONIBLE,
  NOM_FICHIER_EXPORT_AUDIT,
} from "@/lib/auth/bff-audit";

/**
 * Relais BFF du journal d'audit (US-03-07, US-18-03, FR-AUD-001..004,
 * UX-IAM-07) : liste assainie (événements + pagination), liste blanche des
 * filtres transmis (`result` inclus), export CSV enrichi relayé en pièce
 * jointe seulement s'il porte l'en-tête attendu. En-tête
 * `Authorization: Bearer` issu du cookie `HttpOnly`, refus sans cookie sans
 * appel API, purge sur `401`, pannes amont traduites génériquement et erreurs
 * métier (`403`, `422`) relayées telles quelles. Aucune donnée réelle.
 */

const COOKIE_ACCES = "saas_access=jeton-acces-cookie";
const EVENEMENT_ID = "0195f000-0000-7000-8000-000000000100";
const ACTOR_ID = "0195f000-0000-7000-8000-000000000010";
const TARGET_ID = "0195f000-0000-7000-8000-000000000020";
const MEMBERSHIP_ID = "0195f000-0000-7000-8000-000000000030";

function requete(url: string, cookie?: string): Request {
  const headers: Record<string, string> = {};
  if (cookie) headers.Cookie = cookie;
  return new Request(`http://localhost:3000${url}`, {
    method: "GET",
    headers,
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

const EVENEMENT = {
  id: EVENEMENT_ID,
  created_at: "2026-12-21T10:00:00Z",
  actor_user_id: ACTOR_ID,
  actor_email: "owner@example.rdc",
  action: "iam.role_assigned",
  result: "success",
  resource_type: "tenant_membership",
  resource_id: MEMBERSHIP_ID,
  request_id: "req_audit_1",
  ip_address: "203.0.113.10",
  device: "Chrome · Windows",
  before_data: { status: "active" },
  after_data: { status: "assigned" },
  metadata: {
    user_id: TARGET_ID,
    email_masked: "m***@example.rdc",
    role_code: "ENSEIGNANT",
    role_name: "Enseignant",
    scope: "tenant",
    scopes: [],
  },
};

const PAGINATION = { page: 1, page_size: 20, total: 1, total_pages: 1 };

const CSV = `${ENTETE_CSV_AUDIT}\n2026-12-21T10:00:00Z,owner@example.rdc,iam.role_assigned,success,tenant_membership,${MEMBERSHIP_ID},m***@example.rdc,Enseignant,Établissement,203.0.113.10,Chrome · Windows,"{""status"":""active""}","{""status"":""assigned""}",req_audit_1,"{""role_code"":""ENSEIGNANT""}"\n`;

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

describe("BFF — liste du journal d'audit", () => {
  it("relaie la liste assainie (événements et pagination uniquement)", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({
          events: [
            {
              ...EVENEMENT,
              secret_interne: "ne-doit-pas-fuiter",
            },
          ],
          pagination: { ...PAGINATION, total_raw: 42 },
          debug: "champ-interne",
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await auditGET(
      requete("/api/audit", `autre=1; ${COOKIE_ACCES}`),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const corps = await reponse.json();
    expect(corps).toEqual({ events: [EVENEMENT], pagination: PAGINATION });
    const texte = JSON.stringify(corps);
    expect(texte).not.toContain("ne-doit-pas-fuiter");
    expect(texte).not.toContain("champ-interne");
    expect(corps.events[0].result).toBe("success");
    expect(corps.events[0].ip_address).toBe("203.0.113.10");
    expect(corps.events[0].device).toBe("Chrome · Windows");
    expect(corps.events[0].before_data).toEqual({ status: "active" });
    expect(corps.events[0].after_data).toEqual({ status: "assigned" });

    const { url, init } = entetesAppel(fetchMock);
    expect(url).toBe("http://backend.test/api/v1/audit/events");
    expect(init.method).toBe("GET");
    const entetes = init.headers as Record<string, string>;
    expect(entetes.Authorization).toBe("Bearer jeton-acces-cookie");
  });

  it("ne transmet que les filtres connus et ignore les clés inconnues ou trop longues", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(
      reponseApi(
        200,
        JSON.stringify({ events: [], pagination: { ...PAGINATION, total: 0 } }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const valeursEnTrop = "a".repeat(200);
    const parametres = new URLSearchParams({
      action: "iam.role_assigned",
      result: "refused",
      actor_user_id: ACTOR_ID,
      resource_type: "tenant_membership",
      resource_id: MEMBERSHIP_ID,
      target_user_id: TARGET_ID,
      from: "2026-12-01",
      to: "2026-12-21",
      page: "2",
      page_size: "20",
      inconnu: "secret",
      email: "eleve@example.rdc",
      target_email: "eleve@example.rdc",
    });
    parametres.append("resource_type", valeursEnTrop);
    const reponse = await auditGET(
      requete(`/api/audit?${parametres.toString()}`, COOKIE_ACCES),
    );

    expect(reponse.status).toBe(200);
    const { url } = entetesAppel(fetchMock);
    const appele = new URL(url);
    expect(appele.origin).toBe("http://backend.test");
    expect(appele.pathname).toBe("/api/v1/audit/events");
    expect([...appele.searchParams.keys()].sort()).toEqual(
      [
        "action",
        "actor_user_id",
        "from",
        "page",
        "page_size",
        "resource_id",
        "resource_type",
        "result",
        "target_user_id",
        "to",
      ].sort(),
    );
    for (const cle of appele.searchParams.keys()) {
      expect(appele.searchParams.get(cle)).not.toBe("secret");
      expect(appele.searchParams.get(cle)).not.toContain("eleve@example.rdc");
    }
    expect(appele.searchParams.get("action")).toBe("iam.role_assigned");
    expect(appele.searchParams.get("result")).toBe("refused");
    expect(appele.searchParams.get("target_user_id")).toBe(TARGET_ID);
    expect(appele.searchParams.get("from")).toBe("2026-12-01");
    expect(appele.searchParams.get("to")).toBe("2026-12-21");
    expect(appele.searchParams.get("page")).toBe("2");
    expect(appele.searchParams.get("page_size")).toBe("20");
    expect(url).not.toContain("inconnu");
    expect(url).not.toContain("target_email");
    expect(url).not.toContain(valeursEnTrop);
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await auditGET(requete("/api/audit"));

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, erreurApiJson("SESSION_INVALID"))),
    );

    const reponse = await auditGET(requete("/api/audit", COOKIE_ACCES));

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    const cookies = reponse.headers.getSetCookie();
    expect(cookies.some((cookie) => cookie.startsWith("saas_access=;"))).toBe(
      true,
    );
    expect(
      cookies.some(
        (cookie) =>
          cookie.startsWith("saas_refresh=;") && cookie.includes("Max-Age=0"),
      ),
    ).toBe(true);
  });

  it("relaie 403 FORBIDDEN et 422 VALIDATION_ERROR tels quels", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN"))),
    );

    const refus = await auditGET(requete("/api/audit", COOKIE_ACCES));
    expect(refus.status).toBe(403);
    expect((await refus.json()).code).toBe("FORBIDDEN");

    const validation = JSON.stringify({
      code: "VALIDATION_ERROR",
      message: "Les filtres du journal d'audit sont invalides.",
      details: ["from : La date de début doit être au format AAAA-MM-JJ."],
      request_id: "req_audit_422",
      trace_id: null,
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(422, validation)),
    );

    const invalide = await auditGET(
      requete("/api/audit?from=2026-02-30", COOKIE_ACCES),
    );
    expect(invalide.status).toBe(422);
    const corps = await invalide.json();
    expect(corps.code).toBe("VALIDATION_ERROR");
    expect(corps.details).toEqual([
      "from : La date de début doit être au format AAAA-MM-JJ.",
    ]);
  });

  it("traduit une panne amont en 503 générique sans fuite du corps brut", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(reponseApi(500, "panique interne: connection pool")),
    );

    const reponse = await auditGET(requete("/api/audit", COOKIE_ACCES));

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_AUDIT_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("connection pool");
  });

  it("rejette une liste inexploitable ou illisible en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(
          reponseApi(
            200,
            JSON.stringify({
              events: [{ ...EVENEMENT, metadata: ["pas-un-objet"] }],
              pagination: PAGINATION,
            }),
          ),
        )
        .mockResolvedValueOnce(
          reponseApi(
            200,
            JSON.stringify({
              events: [{ ...EVENEMENT, result: "ok" }],
              pagination: PAGINATION,
            }),
          ),
        )
        .mockResolvedValueOnce(
          reponseApi(
            200,
            JSON.stringify({ events: [], pagination: { page: 0 } }),
          ),
        )
        .mockResolvedValueOnce(reponseApi(200, "pas du json")),
    );

    for (let essai = 0; essai < 4; essai += 1) {
      const reponse = await auditGET(requete("/api/audit", COOKIE_ACCES));
      expect(reponse.status).toBe(502);
      expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    }
  });
});

describe("BFF — export CSV du journal d'audit", () => {
  it("relaie le CSV en pièce jointe non mise en cache avec les filtres autorisés", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const fetchMock = vi.fn().mockResolvedValue(reponseApi(200, CSV));
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await auditExportGET(
      requete(
        `/api/audit/export?action=iam.role_assigned&result=success&target_user_id=${TARGET_ID}&inconnu=secret&page=3`,
        COOKIE_ACCES,
      ),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Content-Type")).toBe("text/csv; charset=utf-8");
    expect(reponse.headers.get("Content-Disposition")).toBe(
      `attachment; filename="${NOM_FICHIER_EXPORT_AUDIT}"`,
    );
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    // Le BOM UTF-8 est conservé sur le fil ; `Response.text()` le retire au décodage.
    expect(await reponse.text()).toBe(CSV.replace(/^﻿/, ""));

    const { url, init } = entetesAppel(fetchMock);
    const appele = new URL(url);
    expect(appele.origin).toBe("http://backend.test");
    expect(appele.pathname).toBe("/api/v1/audit/events/export");
    expect(appele.searchParams.get("action")).toBe("iam.role_assigned");
    expect(appele.searchParams.get("result")).toBe("success");
    expect(appele.searchParams.get("target_user_id")).toBe(TARGET_ID);
    expect(appele.searchParams.get("page")).toBe("3");
    expect(url).not.toContain("inconnu");
    expect(init.method).toBe("GET");
    expect((init.headers as Record<string, string>).Authorization).toBe(
      "Bearer jeton-acces-cookie",
    );
  });

  it("relaie un classeur Excel en octets, sous son nom", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    const type =
      "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    const octets = new Uint8Array([0x50, 0x4b, 3, 4, 0xff, 0xfe, 0]);
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(octets, { headers: { "Content-Type": type } }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await auditExportGET(
      requete("/api/audit/export?format=xlsx&result=failure", COOKIE_ACCES),
    );

    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Content-Type")).toBe(type);
    expect(reponse.headers.get("Content-Disposition")).toBe(
      'attachment; filename="journal-audit.xlsx"',
    );
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(new Uint8Array(await reponse.arrayBuffer())).toEqual(octets);
    const { url } = entetesAppel(fetchMock);
    expect(new URL(url).searchParams.get("format")).toBe("xlsx");
  });

  it("refuse sans cookie d'accès sans appeler l'API", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const reponse = await auditExportGET(requete("/api/audit/export"));

    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("purge les cookies quand l'API répond 401", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(reponseApi(401, erreurApiJson("SESSION_INVALID"))),
    );

    const reponse = await auditExportGET(
      requete("/api/audit/export", COOKIE_ACCES),
    );

    expect(reponse.status).toBe(401);
    const cookies = reponse.headers.getSetCookie();
    expect(cookies.some((cookie) => cookie.startsWith("saas_access=;"))).toBe(
      true,
    );
  });

  it("relaie les refus 403 et 422 EXPORT_TOO_LARGE tels quels", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(reponseApi(403, erreurApiJson("FORBIDDEN")))
        .mockResolvedValueOnce(
          reponseApi(
            422,
            JSON.stringify({
              code: "EXPORT_TOO_LARGE",
              message: "L'export est limité à 5 000 entrées ; affinez les filtres.",
              details: [],
              request_id: "req_export_422",
              trace_id: null,
            }),
          ),
        ),
    );

    const refuse = await auditExportGET(
      requete("/api/audit/export", COOKIE_ACCES),
    );
    expect(refuse.status).toBe(403);
    expect((await refuse.json()).code).toBe("FORBIDDEN");

    const trop = await auditExportGET(
      requete("/api/audit/export", COOKIE_ACCES),
    );
    expect(trop.status).toBe(422);
    expect((await trop.json()).code).toBe("EXPORT_TOO_LARGE");
  });

  it("rejette un corps 200 sans l'en-tête CSV attendu en 502", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(reponseApi(200, "date,acteur\na,b\n"))
        .mockResolvedValueOnce(reponseApi(200, JSON.stringify({ ok: true }))),
    );

    for (let essai = 0; essai < 2; essai += 1) {
      const reponse = await auditExportGET(
        requete("/api/audit/export", COOKIE_ACCES),
      );
      expect(reponse.status).toBe(502);
      expect((await reponse.json()).code).toBe("INTERNAL_ERROR");
    }
  });

  it("traduit une panne amont en 503 générique dédié à l'export", async () => {
    vi.stubEnv("API_URL", "http://backend.test");
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(reponseApi(503, "surcharge: pool saturé")),
    );

    const reponse = await auditExportGET(
      requete("/api/audit/export", COOKIE_ACCES),
    );

    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(corps.message).toBe(MESSAGE_EXPORT_AUDIT_INDISPONIBLE);
    expect(JSON.stringify(corps)).not.toContain("pool saturé");
  });
});
