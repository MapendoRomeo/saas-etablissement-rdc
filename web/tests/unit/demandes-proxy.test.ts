// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { POST } from "@/app/api/school-applications/route";
import { POST as RENVOYER } from "@/app/api/school-applications/resend/route";
import { POST as REPONDRE } from "@/app/api/school-applications/[token]/reply/route";
import { GET } from "@/app/api/school-applications/[token]/route";

/** Relais des demandes d'inscription : sans session, et rien de plus que le nécessaire. */

const URL_SITE = "http://localhost:3000/api/school-applications";
const JETON = "a".repeat(64);
const amont = vi.fn<(url: string, init: RequestInit) => Promise<Response>>();

const envoi = (url: string, corps: string, entetes: Record<string, string> = {}) =>
  new Request(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-Forwarded-For": "203.0.113.7",
      "User-Agent": "Navigateur de test",
      cookie: "saas_access=secret",
      ...entetes,
    },
    body: corps,
  });
const deposer = (corps: string, entetes?: Record<string, string>) =>
  POST(envoi(URL_SITE, corps, entetes));
const suivre = (token: string) =>
  GET(new Request(`${URL_SITE}/${token}`, { headers: { "X-Forwarded-For": "203.0.113.7" } }), {
    params: Promise.resolve({ token }),
  });

beforeEach(() => {
  vi.stubEnv("API_URL", "http://api.test/");
  vi.stubGlobal("fetch", amont);
});
afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  amont.mockReset();
});

describe("relais du dépôt", () => {
  it("transmet les champs attendus, l'adresse du visiteur, et aucun cookie", async () => {
    amont.mockResolvedValue(Response.json({ reference: "K7QM-2XRT" }, { status: 201 }));
    const reponse = await deposer(
      JSON.stringify({ school_name: "École du Lac", website: "", intrus: "x" }),
    );
    expect(reponse.status).toBe(201);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(await reponse.json()).toEqual({ reference: "K7QM-2XRT" });
    const [url, init] = amont.mock.calls[0]!;
    expect(url).toBe("http://api.test/api/v1/school-applications");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      school_name: "École du Lac",
      website: "",
    });
    const entetes = new Headers(init.headers);
    expect(entetes.get("X-Forwarded-For")).toBe("203.0.113.7");
    expect(entetes.get("Cookie")).toBeNull();
    expect(entetes.get("Authorization")).toBeNull();
    expect(entetes.get("Idempotency-Key")).toBeNull();
  });

  it("transmet la clé d'un envoi répété, si elle en est une", async () => {
    amont.mockImplementation(async () =>
      Response.json({ reference: "K7QM-2XRT" }, { status: 201 }),
    );
    await deposer("{}", { "Idempotency-Key": "envoi-1234-abcd" });
    await deposer("{}", { "Idempotency-Key": "a b;c" });
    const cles = amont.mock.calls.map(([, init]) =>
      new Headers(init.headers).get("Idempotency-Key"),
    );
    expect(cles).toEqual(["envoi-1234-abcd", null]);
  });

  it("rend tels quels un refus et le délai avant de réessayer", async () => {
    const refus = { code: "TOO_MANY_REQUESTS", message: "Trop.", details: [] };
    amont.mockResolvedValue(
      Response.json(refus, { status: 429, headers: { "Retry-After": "1200" } }),
    );
    const reponse = await deposer("{}");
    expect(reponse.status).toBe(429);
    expect(reponse.headers.get("Retry-After")).toBe("1200");
    expect(await reponse.json()).toEqual(refus);
  });

  it("n'appelle pas l'API pour un corps illisible ou démesuré", async () => {
    for (const corps of ["{", "[]", "null", '"texte"']) {
      expect((await deposer(corps)).status, corps).toBe(400);
    }
    const reponse = await deposer(JSON.stringify({ address: "x".repeat(20_000) }));
    expect(reponse.status).toBe(413);
    expect(amont).not.toHaveBeenCalled();
  });

  it("cache une panne et la page d'erreur d'un intermédiaire", async () => {
    amont.mockRejectedValueOnce(new Error("connect ECONNREFUSED 10.0.0.4"));
    amont.mockResolvedValueOnce(new Response("<html>nginx 502</html>", { status: 502 }));
    for (const statut of [503, 502]) {
      const reponse = await deposer("{}");
      expect(reponse.status).toBe(statut);
      expect(await reponse.text()).not.toMatch(/10\.0\.0\.4|nginx/);
    }
  });
});

describe("relais d'une réponse", () => {
  const repondre = (token: string) =>
    REPONDRE(
      envoi(`${URL_SITE}/${token}/reply`, JSON.stringify({ message: "Ibanda", status: "x" })),
      { params: Promise.resolve({ token }) },
    );

  it("transmet le message à la demande que désigne le jeton", async () => {
    amont.mockResolvedValue(Response.json({ status: "received" }));
    const reponse = await repondre(JETON);
    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const [url, init] = amont.mock.calls[0]!;
    expect(url).toBe(`http://api.test/api/v1/school-applications/${JETON}/reply`);
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({ message: "Ibanda" });
    expect(new Headers(init.headers).get("X-Forwarded-For")).toBe("203.0.113.7");
    expect(new Headers(init.headers).get("Cookie")).toBeNull();
  });

  it("refuse, sans appeler l'API, ce qui n'est pas un jeton", async () => {
    for (const jeton of ["absent", "../platform/tenants", `${JETON}0`]) {
      const reponse = await repondre(jeton);
      expect(reponse.status, jeton).toBe(404);
      expect((await reponse.json()).code).toBe("APPLICATION_NOT_FOUND");
    }
    expect(amont).not.toHaveBeenCalled();
  });
});

describe("relais du renvoi du lien", () => {
  it("transmet la référence et l'adresse, et rien d'autre", async () => {
    amont.mockResolvedValue(Response.json({ message: "Si…" }, { status: 202 }));
    const reponse = await RENVOYER(
      envoi(
        `${URL_SITE}/resend`,
        JSON.stringify({ reference: "K7QM-2XRT", email: "a@ecole.example", token: "x" }),
      ),
    );
    expect(reponse.status).toBe(202);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const [url, init] = amont.mock.calls[0]!;
    expect(url).toBe("http://api.test/api/v1/school-applications/resend");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      reference: "K7QM-2XRT",
      email: "a@ecole.example",
    });
    expect(new Headers(init.headers).get("X-Forwarded-For")).toBe("203.0.113.7");
    expect(new Headers(init.headers).get("Cookie")).toBeNull();
  });
});

describe("relais du suivi", () => {
  it("lit la demande que désigne le jeton", async () => {
    amont.mockResolvedValue(Response.json({ status: "received" }));
    const reponse = await suivre(JETON);
    expect(reponse.status).toBe(200);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    const [url, init] = amont.mock.calls[0]!;
    expect(url).toBe(`http://api.test/api/v1/school-applications/${JETON}`);
    expect(new Headers(init.headers).get("X-Forwarded-For")).toBe("203.0.113.7");
  });

  it("refuse, sans appeler l'API, ce qui n'est pas un jeton", async () => {
    for (const jeton of ["", "absent", "../platform/tenants", `${JETON}0`, "A".repeat(64)]) {
      const reponse = await suivre(jeton);
      expect(reponse.status, jeton).toBe(404);
      expect((await reponse.json()).code).toBe("APPLICATION_NOT_FOUND");
    }
    expect(amont).not.toHaveBeenCalled();
  });
});
