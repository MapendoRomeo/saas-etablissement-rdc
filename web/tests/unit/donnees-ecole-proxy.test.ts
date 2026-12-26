// @vitest-environment node
import { afterEach, describe, expect, it, vi } from "vitest";
import { POST as connexionPOST } from "@/app/api/auth/login/route";
import { POST as deconnexionPOST } from "@/app/api/auth/logout/route";
import { POST as secondFacteurPOST } from "@/app/api/auth/mfa/verify/route";
import { GET, POST } from "@/app/api/v1/[...chemin]/route";

/**
 * École suspendue ou archivée : le ticket remis à son propriétaire reste côté serveur du
 * site, dans un cookie limité aux routes de la copie des données.
 */

const ORIGINE = "https://ecole.example";
const TICKET = "ticket.de.sortie";
const FERMEES = "/api/v1/closed-schools";

const json = (corps: unknown, statut = 200) =>
  new Response(JSON.stringify(corps), {
    status: statut,
    headers: { "Content-Type": "application/json" },
  });

const refusSortie = () =>
  json(
    {
      code: "TENANT_INACTIVE",
      message: "Cette école est fermée.",
      details: [],
      request_id: "req-1",
      trace_id: "trace-1",
      data: {
        school_exit: {
          ticket: TICKET,
          expires_in: 1800,
          schools: [{ tenant_id: "e-9", tenant_name: "Lycée Kasaï", status: "archived" }],
        },
      },
    },
    403,
  );

function requete(chemin: string, methode: string, cookies = "", corps?: unknown) {
  return new Request(`${ORIGINE}${chemin}`, {
    method: methode,
    headers: {
      Host: "ecole.example",
      Origin: ORIGINE,
      "Content-Type": "application/json",
      ...(cookies ? { Cookie: cookies } : {}),
    },
    body: corps === undefined ? undefined : JSON.stringify(corps),
  });
}

/** Fausse API : note le jeton présenté à chaque appel. */
function simuler(...reponses: Response[]) {
  const porteurs: (string | null)[] = [];
  vi.stubGlobal("fetch", async (_url: string, init: RequestInit) => {
    porteurs.push(new Headers(init.headers).get("authorization"));
    const reponse = reponses.shift();
    if (!reponse) throw new Error("appel non prévu");
    return reponse;
  });
  return porteurs;
}

afterEach(() => vi.unstubAllGlobals());

describe("connexion du propriétaire d'une école fermée", () => {
  it.each([
    ["mot de passe", connexionPOST, "/api/auth/login", { email: "a@b.cd", password: "x" }],
    ["second facteur", secondFacteurPOST, "/api/auth/mfa/verify", { mfa_ticket: "t", code: "1" }],
  ] as const)("%s : le ticket va dans un cookie, jamais dans la page", async (_, relais, chemin, corps) => {
    simuler(refusSortie());
    const reponse = await relais(requete(chemin, "POST", "", corps));
    expect(reponse.status).toBe(403);
    const texte = await reponse.text();
    expect(JSON.parse(texte)).toMatchObject({
      code: "SCHOOL_CLOSED_OWNER",
      request_id: "req-1",
    });
    expect(texte).not.toContain(TICKET);
    // La session qui resterait dans ce navigateur, d'un autre compte, s'efface.
    expect(reponse.headers.getSetCookie()).toEqual([
      expect.stringMatching(/^saas_access=; Path=\/; Max-Age=0/),
      expect.stringMatching(/^saas_refresh=; Path=\/api; Max-Age=0/),
      expect.stringMatching(
        /^saas_sortie=ticket\.de\.sortie; Path=\/api\/v1\/closed-schools; Max-Age=1800; HttpOnly; SameSite=Lax/,
      ),
    ]);
  });

  it("relaie tel quel le refus des autres comptes", async () => {
    simuler(json({ code: "TENANT_INACTIVE", message: "…", details: [] }, 403));
    const reponse = await connexionPOST(
      requete("/api/auth/login", "POST", "", { email: "a@b.cd", password: "x" }),
    );
    expect((await reponse.json()).code).toBe("TENANT_INACTIVE");
    expect(reponse.headers.getSetCookie()).toEqual([]);
  });

  it("efface le ticket à la déconnexion", async () => {
    simuler();
    const reponse = await deconnexionPOST(requete("/api/auth/logout", "POST"));
    expect(reponse.headers.getSetCookie()).toContainEqual(
      expect.stringMatching(/^saas_sortie=; Path=\/api\/v1\/closed-schools; Max-Age=0/),
    );
  });
});

describe("relais des écoles fermées", () => {
  const cookie = `saas_sortie=${TICKET}`;

  it("présente le ticket à ces routes, et à elles seules", async () => {
    const porteurs = simuler(json({ items: [] }), json({ id: "c-1" }, 202));
    expect((await GET(requete(FERMEES, "GET", cookie))).status).toBe(200);
    const demande = await POST(
      requete(`${FERMEES}/e-9/data-exports`, "POST", cookie, { documents: true }),
    );
    expect(demande.status).toBe(202);
    expect(porteurs).toEqual([`Bearer ${TICKET}`, `Bearer ${TICKET}`]);
    for (const chemin of ["/api/v1/me", "/api/v1/school/data-exports", "/api/v1/students"]) {
      const reponse = await GET(requete(chemin, "GET", cookie));
      expect(reponse.status).toBe(401);
    }
    expect(porteurs).toHaveLength(2);
  });

  it("sur un ordinateur partagé, le ticket ne sert pas à la personne connectée ensuite", async () => {
    const porteurs = simuler(json({ items: [] }), json({ items: [] }));
    for (const session of ["saas_access=acces-1", "saas_access=acces-1; saas_refresh=r-1"]) {
      const reponse = await GET(requete(FERMEES, "GET", `${cookie}; ${session}`));
      expect(reponse.status).toBe(200);
    }
    expect(porteurs).toEqual(["Bearer acces-1", "Bearer acces-1"]);
  });

  it("dit que l'accès est fini quand le ticket est échu", async () => {
    simuler(json({ code: "SESSION_INVALID", message: "…", details: [] }, 401));
    expect((await GET(requete(FERMEES, "GET", cookie))).status).toBe(401);
  });

  it("n'appelle rien sans ticket ni session", async () => {
    const porteurs = simuler();
    expect((await GET(requete(FERMEES, "GET"))).status).toBe(401);
    expect(porteurs).toEqual([]);
  });
});
