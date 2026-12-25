// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  DELETE,
  GET,
  PATCH,
  POST,
  PUT,
} from "@/app/api/v1/[...chemin]/route";
import { GET as sessionGET } from "@/app/api/auth/session/route";
import {
  TAILLE_MAX_JSON,
  cheminApiAutorise,
} from "@/lib/auth/bff-relais";

/**
 * Relais générique `/api/v1/*` : seule porte entre le navigateur et l'API
 * métier. Ces tests couvrent chaque barrière et la prolongation de session.
 */

const ORIGINE = "https://ecole.example";
const COOKIES = "saas_access=acces-1; saas_refresh=rafraichissement-1";

type Options = {
  methode?: string;
  corps?: BodyInit;
  entetes?: Record<string, string>;
  cookies?: string;
};

function requete(chemin: string, options: Options = {}): Request {
  const { methode = "GET", corps, entetes, cookies = COOKIES } = options;
  const headers = new Headers({
    Host: "ecole.example",
    ...(methode === "GET" ? {} : { Origin: ORIGINE }),
    ...(typeof corps === "string" ? { "Content-Type": "application/json" } : {}),
    ...entetes,
  });
  if (cookies) headers.set("Cookie", cookies);
  return new Request(`${ORIGINE}${chemin}`, {
    method: methode,
    headers,
    body: corps,
  });
}

function json(corps: unknown, statut = 200, entetes = {}): Response {
  return new Response(JSON.stringify(corps), {
    status: statut,
    headers: { "Content-Type": "application/json", ...entetes },
  });
}

const refusSession = () =>
  json({ code: "SESSION_INVALID", message: "…", details: [] }, 401);

function jetons(numero: number) {
  return json({
    selection_required: false,
    access_token: `acces-${numero}`,
    refresh_token: `rafraichissement-${numero}`,
    expires_in: 900,
    refresh_expires_in: 2_592_000,
  });
}

type Appel = { url: string; init: RequestInit; entetes: Headers };
let appels: Appel[];

/** Installe une fausse API ; `repondre` reçoit chaque appel dans l'ordre. */
function installerApi(repondre: (appel: Appel) => Response | Promise<Response>) {
  vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
    const appel = { url, init, entetes: new Headers(init.headers) };
    appels.push(appel);
    return repondre(appel);
  });
}

const estRafraichissement = ({ url }: Appel) => url.endsWith("/auth/refresh");

beforeEach(() => {
  appels = [];
  vi.stubEnv("API_URL", "http://api.interne:8081/");
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("relais API — chemins", () => {
  it.each([
    "/api/v1/students",
    "/api/v1/students/0192f0c1-1c1d-7cc0-9a3e-0f3b9f0f4a11",
    "/api/v1/report-cards/1/pdf",
    "/api/v1/tenant/education-levels",
    "/api/v1/platform/plans",
    "/api/v1/me",
    // Lien signé : l'en-tête, la charge et la signature du plus long jeton émis.
    `/api/v1/downloads/${"e".repeat(36)}.${"y".repeat(374)}.${"J-_".repeat(14)}Q`,
  ])("accepte %s", (chemin) => {
    expect(cheminApiAutorise(chemin)).toBe(chemin);
  });

  it.each([
    ["domaine hors liste", "/api/v1/internal/secrets"],
    ["authentification", "/api/v1/auth/login"],
    ["racine", "/api/v1/"],
    ["autre version", "/api/v2/students"],
    ["double barre", "/api/v1/students//medical"],
    ["barre finale", "/api/v1/students/"],
    ["remontée", "/api/v1/students/../auth/login"],
    ["remontée encodée", "/api/v1/students/%2e%2e/auth/login"],
    ["barre encodée", "/api/v1/students/..%2Fauth"],
    ["double encodage", "/api/v1/students/%252e%252e/auth"],
    ["barre inverse", "/api/v1/students\\..\\auth"],
    ["octet nul", "/api/v1/students/%00"],
    ["points internes", "/api/v1/students/a..b"],
    ["segment caché", "/api/v1/students/.git"],
    ["paramètre de chemin", "/api/v1/students;/auth"],
    ["chemin trop long", `/api/v1/students/${"a".repeat(600)}`],
  ])("refuse : %s", (_cas, chemin) => {
    expect(cheminApiAutorise(chemin)).toBeNull();
  });

  it("répond 404 sans appeler l'API pour un chemin refusé", async () => {
    installerApi(() => json({}));
    for (const chemin of [
      "/api/v1/auth/login",
      "/api/v1/students/%2e%2e/auth/login",
      "/api/v1/students/..%2Fauth",
      `/api/v1/students?q=${"a".repeat(5_000)}`,
    ]) {
      const reponse = await GET(requete(chemin));
      expect(reponse.status, chemin).toBe(404);
      expect((await reponse.json()).code).toBe("NOT_FOUND");
    }
    expect(appels).toHaveLength(0);
  });
});

describe("relais API — transmission", () => {
  it("convertit le cookie en Bearer et transmet chemin et paramètres", async () => {
    installerApi(() => json({ items: [] }, 200, { ETag: '"3"' }));

    const reponse = await GET(
      requete("/api/v1/students?q=Kab%C3%A9ya&page=2", {
        entetes: { Authorization: "Bearer forge", "X-Tenant-Id": "autre" },
      }),
    );

    expect(reponse.status).toBe(200);
    expect(await reponse.json()).toEqual({ items: [] });
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.get("X-Content-Type-Options")).toBe("nosniff");
    expect(reponse.headers.get("ETag")).toBe('"3"');
    expect(reponse.headers.getSetCookie()).toEqual([]);
    expect(appels).toHaveLength(1);
    const { url, entetes } = appels[0]!;
    expect(url).toBe(
      "http://api.interne:8081/api/v1/students?q=Kab%C3%A9ya&page=2",
    );
    expect(entetes.get("Authorization")).toBe("Bearer acces-1");
    // Rien de ce que la page pourrait forger n'atteint l'API.
    expect(entetes.get("X-Tenant-Id")).toBeNull();
    expect(entetes.get("Cookie")).toBeNull();
  });

  it("transmet corps, clé d'idempotence, If-Match et step-up", async () => {
    // Numéro d'envoi, unique par saisie : ce n'est pas un secret.
    const envoi = "envoi-12345678";
    installerApi(() => json({ id: "p-1" }, 201));
    const reponse = await POST(
      requete("/api/v1/finance/payments", {
        methode: "POST",
        corps: '{"amount_minor":125000}',
        cookies: `${COOKIES}; saas_stepup=preuve-recente`,
        entetes: { "Idempotency-Key": envoi, "If-Match": '"7"' },
      }),
    );
    expect(reponse.status).toBe(201);
    const { init, entetes } = appels[0]!;
    expect(init.method).toBe("POST");
    expect(new TextDecoder().decode(init.body as ArrayBuffer)).toBe(
      '{"amount_minor":125000}',
    );
    expect(entetes.get("Content-Type")).toBe("application/json");
    expect(entetes.get("Idempotency-Key")).toBe(envoi);
    expect(entetes.get("If-Match")).toBe('"7"');
    expect(entetes.get("X-Step-Up-Token")).toBe("preuve-recente");
  });

  it("laisse revérifier une image, et ne laisse rien d'autre se garder", async () => {
    const REVALIDATION = "private, no-cache";
    const lire = async (
      type: string | null,
      { statut = 200, cache = REVALIDATION, cookies = COOKIES } = {},
    ) => {
      installerApi((appel) =>
        estRafraichissement(appel)
          ? jetons(2)
          : new Response(statut === 304 ? null : "octets", {
              status: statut,
              headers: {
                ETag: '"empreinte"',
                "Cache-Control": cache,
                ...(type ? { "Content-Type": type } : {}),
              },
            }),
      );
      return GET(
        requete("/api/v1/school/images/logo", {
          cookies,
          entetes: { "If-None-Match": '"empreinte"' },
        }),
      );
    };

    const inchangee = await lire(null, { statut: 304 });
    expect(appels[0]!.entetes.get("If-None-Match")).toBe('"empreinte"');
    expect(inchangee.status).toBe(304);
    expect(inchangee.headers.get("ETag")).toBe('"empreinte"');
    expect(inchangee.headers.get("Cache-Control")).toBe(REVALIDATION);
    for (const type of ["image/png", "image/jpeg"]) {
      const image = await lire(type);
      expect(image.headers.get("Cache-Control"), type).toBe(REVALIDATION);
    }

    for (const type of ["application/pdf", "application/json", "image/webp"]) {
      const reponse = await lire(type);
      expect(reponse.headers.get("Cache-Control"), type).toBe("no-store");
    }
    const datee = await lire("image/png", { cache: "private, max-age=60" });
    expect(datee.headers.get("Cache-Control")).toBe("no-store");
    // Une réponse qui porte des jetons ne se garde jamais.
    const prolongee = await lire("image/png", { cookies: "saas_refresh=r" });
    expect(prolongee.headers.getSetCookie()).toHaveLength(2);
    expect(prolongee.headers.get("Cache-Control")).toBe("no-store");
  });

  it.each([
    ["PUT", PUT],
    ["PATCH", PATCH],
    ["DELETE", DELETE],
  ] as const)("relaie %s et une réponse sans corps", async (methode, relais) => {
    installerApi(() => new Response(null, { status: 204 }));
    const reponse = await relais(requete("/api/v1/staff/1", { methode }));
    expect(reponse.status).toBe(204);
    expect(appels[0]!.init.method).toBe(methode);
  });

  it("relaie une erreur métier avec sa référence", async () => {
    installerApi(() =>
      json({ code: "VERSION_CONFLICT", message: "Modifié.", details: [] }, 409, {
        "X-Request-Id": "req_9",
      }),
    );
    const reponse = await GET(requete("/api/v1/students/1"));
    expect(reponse.status).toBe(409);
    expect(reponse.headers.get("X-Request-Id")).toBe("req_9");
    expect((await reponse.json()).code).toBe("VERSION_CONFLICT");
  });

  it("transmet un PDF en flux avec son nom de fichier", async () => {
    let morceaux = 0;
    installerApi(
      () =>
        new Response(
          new ReadableStream<Uint8Array>({
            pull(controleur) {
              morceaux += 1;
              if (morceaux > 3) controleur.close();
              else controleur.enqueue(new TextEncoder().encode("%PDF"));
            },
          }),
          {
            headers: {
              "Content-Type": "application/pdf",
              "Content-Disposition": 'attachment; filename="bulletin.pdf"',
            },
          },
        ),
    );
    const reponse = await GET(requete("/api/v1/report-cards/1/pdf"));
    expect(reponse.headers.get("Content-Type")).toBe("application/pdf");
    expect(reponse.headers.get("Content-Disposition")).toContain(
      "bulletin.pdf",
    );
    expect(await reponse.text()).toBe("%PDF%PDF%PDF");
  });

  it("transmet un export CSV", async () => {
    installerApi(
      () =>
        new Response("nom;solde\r\n", {
          headers: { "Content-Type": "text/csv; charset=utf-8" },
        }),
    );
    const reponse = await GET(requete("/api/v1/reports/finance/export"));
    expect(reponse.headers.get("Content-Type")).toBe("text/csv; charset=utf-8");
    expect(await reponse.text()).toBe("nom;solde\r\n");
  });

  it.each([
    [200, "text/html", 502],
    [200, "image/svg+xml", 502],
    [502, "text/html", 503],
  ])(
    "n'expose jamais un contenu actif (%i %s)",
    async (statut, type, attendu) => {
      installerApi(
        () =>
          new Response("<script>alert(1)</script>", {
            status: statut,
            headers: { "Content-Type": type },
          }),
      );
      const reponse = await GET(requete("/api/v1/documents/1"));
      expect(reponse.status).toBe(attendu);
      expect(await reponse.text()).not.toContain("script");
    },
  );

  it("rend une erreur lisible pour une route inconnue de l'API", async () => {
    installerApi(() => new Response(null, { status: 404 }));
    const reponse = await GET(requete("/api/v1/students/inconnu/route"));
    expect(reponse.status).toBe(404);
    expect((await reponse.json()).code).toBe("NOT_FOUND");
  });

  it("répond 503 si l'API est injoignable", async () => {
    installerApi(() => Promise.reject(new TypeError("ECONNREFUSED")));
    const reponse = await GET(requete("/api/v1/students"));
    expect(reponse.status).toBe(503);
    const corps = await reponse.json();
    expect(corps.code).toBe("SERVICE_UNAVAILABLE");
    expect(JSON.stringify(corps)).not.toContain("ECONNREFUSED");
  });
});

describe("relais API — origine des mutations", () => {
  const envoyer = (entetes: Record<string, string>) =>
    POST(
      requete("/api/v1/students", { methode: "POST", corps: "{}", entetes }),
    );

  it.each([
    ["autre site", { Origin: "https://pirate.example" }],
    ["sous-domaine", { Origin: "https://a.ecole.example" }],
    ["autre port", { Origin: "https://ecole.example:8443" }],
    ["origine opaque", { Origin: "null" }],
  ])("refuse : %s", async (_cas, entetes) => {
    installerApi(() => json({}));
    const reponse = await envoyer(entetes);
    expect(reponse.status).toBe(403);
    expect((await reponse.json()).code).toBe("CSRF_REJECTED");
    expect(appels).toHaveLength(0);
  });

  it("refuse une mutation sans aucune preuve d'origine", async () => {
    installerApi(() => json({}));
    const sansOrigine = requete("/api/v1/students/1", { methode: "DELETE" });
    sansOrigine.headers.delete("Origin");
    expect((await DELETE(sansOrigine)).status).toBe(403);

    sansOrigine.headers.set("Sec-Fetch-Site", "cross-site");
    expect((await DELETE(sansOrigine)).status).toBe(403);
    expect(appels).toHaveLength(0);

    sansOrigine.headers.set("Sec-Fetch-Site", "same-origin");
    expect((await DELETE(sansOrigine)).status).toBe(200);
  });

  it("compare à l'hôte public derrière un mandataire", async () => {
    installerApi(() => json({}));
    const reponse = await envoyer({
      Host: "web:3000",
      "X-Forwarded-Host": "ecole.example",
    });
    expect(reponse.status).toBe(200);
  });
});

describe("relais API — corps", () => {
  it("refuse un corps trop volumineux, annoncé ou constaté", async () => {
    installerApi(() => json({}));
    const annonce = requete("/api/v1/students", {
      methode: "POST",
      corps: "{}",
      entetes: { "Content-Length": String(TAILLE_MAX_JSON + 1) },
    });
    expect((await POST(annonce)).status).toBe(413);

    const constate = requete("/api/v1/students", {
      methode: "POST",
      corps: JSON.stringify({ note: "a".repeat(TAILLE_MAX_JSON) }),
    });
    const reponse = await POST(constate);
    expect(reponse.status).toBe(413);
    expect((await reponse.json()).code).toBe("PAYLOAD_TOO_LARGE");
    expect(appels).toHaveLength(0);
  });

  it("refuse un type de corps inattendu", async () => {
    installerApi(() => json({}));
    const reponse = await POST(
      requete("/api/v1/students", {
        methode: "POST",
        corps: new TextEncoder().encode("a=1"),
        entetes: { "Content-Type": "application/x-www-form-urlencoded" },
      }),
    );
    expect(reponse.status).toBe(415);
    expect(appels).toHaveLength(0);
  });

  it("transmet un téléversement avec sa frontière", async () => {
    installerApi(() => json({}, 201));
    const formulaire = new FormData();
    formulaire.set("file", new Blob(["contenu"]), "acte.pdf");
    const reponse = await POST(
      requete("/api/v1/documents", { methode: "POST", corps: formulaire }),
    );
    expect(reponse.status).toBe(201);
    expect(appels[0]!.entetes.get("Content-Type")).toMatch(
      /^multipart\/form-data; boundary=/,
    );
  });
});

describe("relais API — prolongation de session", () => {
  it("prolonge une seule fois sur 401 et rejoue la même requête", async () => {
    installerApi((appel) => {
      if (estRafraichissement(appel)) return jetons(2);
      return appel.entetes.get("Authorization") === "Bearer acces-2"
        ? json({ id: "e-1" }, 201)
        : refusSession();
    });

    const reponse = await POST(
      requete("/api/v1/students", { methode: "POST", corps: '{"nom":"K"}' }),
    );

    expect(reponse.status).toBe(201);
    expect(appels.map(({ url }) => new URL(url).pathname)).toEqual([
      "/api/v1/students",
      "/api/v1/auth/refresh",
      "/api/v1/students",
    ]);
    expect(
      new TextDecoder().decode(appels[2]!.init.body as ArrayBuffer),
    ).toBe('{"nom":"K"}');

    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(2);
    expect(cookies[0]).toMatch(/^saas_access=acces-2; Path=\/; .*HttpOnly/);
    expect(cookies[1]).toMatch(
      /^saas_refresh=rafraichissement-2; Path=\/api; .*HttpOnly/,
    );
    // Les jetons ne quittent le serveur que dans des cookies `HttpOnly`.
    expect(await reponse.text()).not.toMatch(/acces-2|rafraichissement-2/);
  });

  it("prolonge d'emblée quand le cookie d'accès a expiré", async () => {
    installerApi((appel) =>
      estRafraichissement(appel) ? jetons(2) : json({ items: [] }),
    );
    const reponse = await GET(
      requete("/api/v1/students", { cookies: "saas_refresh=r-1" }),
    );
    expect(reponse.status).toBe(200);
    expect(appels).toHaveLength(2);
  });

  it("n'échange le jeton qu'une fois pour des lectures simultanées", async () => {
    // L'API révoque toute la famille si un jeton consommé réapparaît.
    let consomme = false;
    installerApi(async (appel) => {
      if (estRafraichissement(appel)) {
        if (consomme) return refusSession();
        consomme = true;
        await new Promise((suite) => setTimeout(suite, 20));
        return jetons(2);
      }
      return appel.entetes.get("Authorization") === "Bearer acces-2"
        ? json({ items: [] })
        : refusSession();
    });

    const reponses = await Promise.all([
      GET(requete("/api/v1/students")),
      GET(requete("/api/v1/me")),
      GET(requete("/api/v1/finance/invoices")),
    ]);
    // Requête partie avec les anciens cookies juste après l'échange.
    reponses.push(await GET(requete("/api/v1/attendance/today")));

    expect(reponses.map(({ status }) => status)).toEqual([200, 200, 200, 200]);
    expect(appels.filter(estRafraichissement)).toHaveLength(1);
  });

  describe("quand la réponse portant les nouveaux cookies se perd", () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    /** API fidèle : un jeton consommé qui réapparaît révoque la session. */
    function installerRotation() {
      let numero = 1;
      let revoquee = false;
      const consommes = new Set<string>();
      installerApi((appel) => {
        if (estRafraichissement(appel)) {
          const { refresh_token: jeton } = JSON.parse(
            appel.init.body as string,
          ) as { refresh_token: string };
          if (consommes.has(jeton)) revoquee = true;
          if (revoquee) return refusSession();
          consommes.add(jeton);
          numero += 1;
          return jetons(numero);
        }
        return !revoquee &&
          appel.entetes.get("Authorization") === `Bearer acces-${numero}`
          ? json({ items: [] })
          : refusSession();
      });
    }
    const lire = (cookies: string) =>
      GET(requete("/api/v1/students", { cookies }));

    it("remet les mêmes jetons au lieu de faire révoquer la session", async () => {
      installerRotation();
      await lire("saas_refresh=rafraichissement-1");
      await vi.advanceTimersByTimeAsync(5 * 60_000);
      const reponse = await lire("saas_refresh=rafraichissement-1");
      expect(reponse.status).toBe(200);
      expect(reponse.headers.getSetCookie()[1]).toContain("rafraichissement-2");
      expect(appels.filter(estRafraichissement)).toHaveLength(1);
    });

    it("prolonge depuis le jeton jamais reçu si l'accès a expiré entre-temps", async () => {
      installerRotation();
      await lire("saas_refresh=rafraichissement-1");
      await vi.advanceTimersByTimeAsync(60 * 60_000);
      const reponse = await lire("saas_refresh=rafraichissement-1");
      expect(reponse.status).toBe(200);
      expect(reponse.headers.getSetCookie()[1]).toContain("rafraichissement-3");
    });

    it("laisse l'API détecter une réutilisation une fois la réception confirmée", async () => {
      installerRotation();
      await lire("saas_refresh=rafraichissement-1");
      // Le navigateur présente le nouveau jeton : il l'a bien reçu.
      await lire("saas_access=acces-2; saas_refresh=rafraichissement-2");
      await vi.advanceTimersByTimeAsync(31_000);
      const reponse = await lire("saas_refresh=rafraichissement-1");
      expect(reponse.status).toBe(401);
      expect(appels.filter(estRafraichissement)).toHaveLength(2);
    });
  });

  it("partage l'échange avec le relais d'authentification", async () => {
    installerApi((appel) => {
      if (estRafraichissement(appel)) return jetons(2);
      if (appel.entetes.get("Authorization") !== "Bearer acces-2") {
        return refusSession();
      }
      return json({
        user_id: "u-1",
        email: "a@b.cd",
        items: [],
        tenant: { membership_id: "m", tenant_id: "t", tenant_name: "École" },
        memberships: [],
      });
    });
    const [metier, session] = await Promise.all([
      GET(requete("/api/v1/students")),
      sessionGET(requete("/api/auth/session")),
    ]);
    expect([metier.status, session.status]).toEqual([200, 200]);
    expect(appels.filter(estRafraichissement)).toHaveLength(1);
  });

  it("purge les cookies si la prolongation est refusée", async () => {
    installerApi(refusSession);
    const reponse = await GET(requete("/api/v1/students"));
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("SESSION_INVALID");
    const cookies = reponse.headers.getSetCookie();
    expect(cookies).toHaveLength(2);
    for (const cookie of cookies) expect(cookie).toContain("Max-Age=0");
  });

  it("ne boucle pas si l'accès prolongé est encore refusé", async () => {
    installerApi((appel) =>
      estRafraichissement(appel) ? jetons(2) : refusSession(),
    );
    const reponse = await GET(requete("/api/v1/students"));
    expect(reponse.status).toBe(401);
    expect(appels).toHaveLength(3);
    expect(reponse.headers.getSetCookie()[0]).toContain("Max-Age=0");
  });

  it("garde la session si l'API est en panne pendant la prolongation", async () => {
    installerApi((appel) =>
      estRafraichissement(appel) ? json({}, 503) : refusSession(),
    );
    const reponse = await GET(requete("/api/v1/students"));
    expect(reponse.status).toBe(503);
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("remet les nouveaux jetons même si la requête rejouée échoue", async () => {
    installerApi((appel) => {
      if (estRafraichissement(appel)) return jetons(2);
      if (appel.entetes.get("Authorization") === "Bearer acces-2") {
        throw new TypeError("coupure");
      }
      return refusSession();
    });
    const reponse = await GET(requete("/api/v1/students"));
    expect(reponse.status).toBe(503);
    // Sinon le navigateur représenterait l'ancien jeton, déjà consommé.
    expect(reponse.headers.getSetCookie()[1]).toContain("rafraichissement-2");
  });

  it("ne confond pas un step-up requis avec une session expirée", async () => {
    installerApi(() =>
      json({ code: "STEP_UP_REQUIRED", message: "…", details: [] }, 401),
    );
    const reponse = await POST(
      requete("/api/v1/payroll/runs/1/pay", { methode: "POST", corps: "{}" }),
    );
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("STEP_UP_REQUIRED");
    expect(reponse.headers.getSetCookie()).toEqual([]);
    expect(appels).toHaveLength(1);
  });

  it("ne ferme pas la session pour un lien de téléchargement expiré", async () => {
    installerApi(() =>
      json({ code: "DOWNLOAD_LINK_EXPIRED", message: "…", details: [] }, 401),
    );
    const reponse = await GET(requete("/api/v1/downloads/entete.charge.signature"));
    expect(reponse.status).toBe(401);
    expect((await reponse.json()).code).toBe("DOWNLOAD_LINK_EXPIRED");
    expect(reponse.headers.getSetCookie()).toEqual([]);
    expect(appels).toHaveLength(1);
  });

  it("répond 401 sans appeler l'API quand aucun cookie n'est présent", async () => {
    installerApi(() => json({}));
    const reponse = await GET(requete("/api/v1/students", { cookies: "" }));
    expect(reponse.status).toBe(401);
    expect(appels).toHaveLength(0);
  });

  it("préfère le jeton posé au nouveau chemin à un ancien cookie", async () => {
    installerApi((appel) =>
      estRafraichissement(appel) ? jetons(2) : json({ items: [] }),
    );
    // Le navigateur envoie d'abord le cookie au chemin le plus long.
    await GET(
      requete("/api/v1/students", {
        cookies: "saas_refresh=ancien; saas_refresh=actuel",
      }),
    );
    expect(appels[0]!.init.body).toBe('{"refresh_token":"actuel"}');
  });
});
