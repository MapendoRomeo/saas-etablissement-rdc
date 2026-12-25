import { afterEach, describe, expect, it, vi } from "vitest";
import {
  EVENEMENT_SESSION_EXPIREE,
  appelApi,
  nomDeFichier,
  urlApi,
} from "@/lib/api/client";
import { simulerApi } from "../aide/ecran";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("urlApi", () => {
  it("préfixe le chemin, omet le vide et répète les listes", () => {
    expect(
      urlApi("/students", {
        q: "Kabéya & fils",
        page: 2,
        status: ["active", "archived"],
        class_id: null,
        sort: "",
        overdue: false,
      }),
    ).toBe(
      "/api/v1/students?q=Kab%C3%A9ya+%26+fils&page=2&status=active&status=archived&overdue=false",
    );
    expect(urlApi("students")).toBe("/api/v1/students");
    expect(urlApi("/reports/x?format=csv", { from: "2026-09-01" })).toBe(
      "/api/v1/reports/x?format=csv&from=2026-09-01",
    );
  });
});

describe("appelApi", () => {
  it("envoie du JSON avec clé d'idempotence et version", async () => {
    const appels = simulerApi({
      "POST /finance/payments": { statut: 201, corps: { id: "p-1" } },
    });
    const resultat = await appelApi<{ id: string }>(
      "POST",
      "/finance/payments",
      { corps: { amount_minor: 5 }, cleIdempotence: "cle-12345", ifMatch: "3" },
    );
    expect(resultat).toMatchObject({ ok: true, donnees: { id: "p-1" } });
    const { corps, entetes } = appels.mock.calls[0]![0];
    expect(corps).toEqual({ amount_minor: 5 });
    expect(entetes.get("Idempotency-Key")).toBe("cle-12345");
    expect(entetes.get("If-Match")).toBe("3");
  });

  it("laisse le navigateur fixer le type d'un téléversement", async () => {
    const appels = simulerApi({ "POST /documents": { statut: 201 } });
    const corps = new FormData();
    await appelApi("POST", "/documents", { corps });
    expect(appels.mock.calls[0]![0].entetes.get("Content-Type")).toBeNull();
    expect(appels.mock.calls[0]![0].corps).toBe(corps);
  });

  it("rend l'erreur métier, ses détails, sa référence et ses données", async () => {
    simulerApi({
      "PUT /marks/1": {
        statut: 409,
        corps: {
          code: "VERSION_CONFLICT",
          message: "Cette note a changé.",
          details: ["score : modifié", 12],
          request_id: "req_7",
          data: { score: "12.00" },
        },
      },
    });
    expect(await appelApi("PUT", "/marks/1", { corps: {} })).toEqual({
      ok: false,
      statut: 409,
      code: "VERSION_CONFLICT",
      message: "Cette note a changé.",
      details: ["score : modifié"],
      requestId: "req_7",
      data: { score: "12.00" },
    });
  });

  it("remplace un message générique et ne montre jamais une réponse brute", async () => {
    simulerApi({
      "GET /a": {
        statut: 500,
        corps: { code: "INTERNAL_ERROR", message: "sqlx: timeout" },
      },
      "GET /b": () =>
        new Response("<html>nginx</html>", { status: 502 }),
    });
    const [a, b] = [await appelApi("GET", "/a"), await appelApi("GET", "/b")];
    expect(a).toMatchObject({
      message: "L'action n'a pas pu aboutir. Réessayez.",
    });
    expect(b).toMatchObject({ statut: 502, code: "SERVICE_UNAVAILABLE" });
  });

  it("signale une coupure sans lever d'exception", async () => {
    vi.stubGlobal("fetch", () => Promise.reject(new TypeError("coupure")));
    expect(await appelApi("GET", "/me")).toMatchObject({
      ok: false,
      statut: 0,
      code: "NETWORK_ERROR",
    });
  });

  it("annonce une session expirée, mais pas un step-up requis", async () => {
    const ecoute = vi.fn();
    window.addEventListener(EVENEMENT_SESSION_EXPIREE, ecoute);
    const refus = (code: string) => ({ statut: 401, corps: { code } });
    simulerApi({
      "GET /a": refus("STEP_UP_REQUIRED"),
      "GET /b": refus("SESSION_INVALID"),
    });
    await appelApi("GET", "/a");
    expect(ecoute).not.toHaveBeenCalled();
    await appelApi("GET", "/b");
    expect(ecoute).toHaveBeenCalledOnce();
    window.removeEventListener(EVENEMENT_SESSION_EXPIREE, ecoute);
  });

  it("accepte une réponse sans corps", async () => {
    simulerApi({ "DELETE /documents/1": { statut: 204 } });
    expect(await appelApi("DELETE", "/documents/1")).toMatchObject({
      ok: true,
      statut: 204,
    });
  });
});

describe("nomDeFichier", () => {
  it.each([
    ['attachment; filename="bulletin.pdf"', "bulletin.pdf"],
    [
      "attachment; filename=\"x.pdf\"; filename*=UTF-8''Re%C3%A7u%20n%C2%B01.pdf",
      "Reçu n°1.pdf",
    ],
    ["inline", null],
    [null, null],
  ])("%s", (entete, attendu) => expect(nomDeFichier(entete)).toBe(attendu));
});
