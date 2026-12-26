// @vitest-environment node
import { NextRequest } from "next/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { politiqueContenu, proxy } from "@/proxy";

afterEach(() => vi.unstubAllEnvs());

function requete(chemin: string, methode = "GET", entetes = {}) {
  return new NextRequest(`https://ecole.example${chemin}`, {
    method: methode,
    headers: { Host: "ecole.example", ...entetes },
  });
}

describe("proxy", () => {
  it("refuse une mutation d'une autre origine sur tous les relais", async () => {
    for (const chemin of ["/api/users/1/archive", "/api/auth/logout"]) {
      const reponse = proxy(
        requete(chemin, "POST", { Origin: "https://pirate.example" }),
      );
      expect(reponse.status).toBe(403);
      expect((await reponse.json()).code).toBe("CSRF_REJECTED");
    }
    expect(proxy(requete("/api/users", "DELETE")).status).toBe(403);
  });

  it("laisse passer les lectures et les mutations de l'application", () => {
    expect(proxy(requete("/api/users")).status).toBe(200);
    expect(
      proxy(
        requete("/api/users", "POST", { Origin: "https://ecole.example" }),
      ).status,
    ).toBe(200);
  });

  it("pose la politique de contenu sur les pages", () => {
    const politique = proxy(requete("/espace")).headers.get(
      "Content-Security-Policy",
    );
    expect(politique).toContain("frame-ancestors 'none'");
    expect(politique).toContain("object-src 'none'");
    expect(politique).not.toContain("unsafe-eval");
  });

  it("autorise le stockage configuré au démarrage, et lui seul", () => {
    expect(politiqueContenu(false)).toContain("connect-src 'self';");
    vi.stubEnv("STORAGE_PUBLIC_URL", "https://fichiers.example/bucket");
    expect(politiqueContenu(false)).toContain(
      "connect-src 'self' https://fichiers.example;",
    );
    vi.stubEnv("STORAGE_PUBLIC_URL", "n'importe quoi; script-src *");
    expect(politiqueContenu(false)).toContain("connect-src 'self';");
  });
});
