import { describe, expect, it } from "vitest";
import { retourSur, suivreRetour, urlConnexion } from "@/lib/navigation";

describe("retour après connexion", () => {
  it("accepte un écran de l'application, avec ses filtres", () => {
    expect(retourSur("/eleves?q=Kab&page=2")).toBe("/eleves?q=Kab&page=2");
  });

  it.each([
    "https://pirate.example/",
    "//pirate.example",
    "/\\pirate.example",
    "\\\\pirate.example",
    "/\t/pirate.example",
    "javascript:alert(1)",
    "eleves",
    "/",
    "/connexion",
    "/connexion/mfa",
    "/api/auth/logout",
    "/x/../api/auth/logout",
    "",
    null,
  ])("refuse %j", (valeur) => {
    expect(retourSur(valeur)).toBeNull();
  });

  it("mémorise l'écran quitté dans l'adresse de connexion", () => {
    expect(urlConnexion("/eleves?page=2")).toBe(
      "/connexion?retour=%2Feleves%3Fpage%3D2",
    );
    expect(urlConnexion("/")).toBe("/connexion");
  });

  it("transmet la demande d'étape en étape puis y revient", () => {
    const demande = { pathname: "/connexion", search: "?retour=%2Feleves" };
    expect(suivreRetour("/connexion/etablissement", demande)).toBe(
      "/connexion/etablissement?retour=%2Feleves",
    );
    expect(suivreRetour("/espace", demande)).toBe("/eleves");
  });

  it("laisse les autres navigations inchangées", () => {
    expect(suivreRetour("/espace", { pathname: "/connexion", search: "" })).toBe(
      "/espace",
    );
    expect(
      suivreRetour("/espace", {
        pathname: "/eleves",
        search: "?retour=%2Froles",
      }),
    ).toBe("/espace");
    expect(
      suivreRetour("/espace", {
        pathname: "/connexion",
        search: "?retour=%2F%2Fpirate.example",
      }),
    ).toBe("/espace");
  });
});
