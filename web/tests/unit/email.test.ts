import { describe, expect, it } from "vitest";
import { EMAIL_MAX_LENGTH, normaliserEmail, validateEmail } from "@/lib/email";

/**
 * Validation d'adresse e-mail côté client (US-02-02) : miroir de
 * `normalize_email` du backend, messages français identiques.
 */
describe("validateEmail", () => {
  it("accepte une adresse valide et normalise espaces et casse", () => {
    expect(validateEmail("eleve@ecole.rdc")).toBeNull();
    expect(validateEmail("  Eleve.Nom@Ecole.Rdc  ")).toBeNull();
    expect(normaliserEmail("  Eleve@Ecole.Rdc ")).toBe("eleve@ecole.rdc");
  });

  it("refuse une adresse vide", () => {
    expect(validateEmail("")).toBe("L'adresse e-mail est obligatoire.");
    expect(validateEmail("   ")).toBe("L'adresse e-mail est obligatoire.");
  });

  it("refuse une adresse trop longue", () => {
    const tropLongue = `${"a".repeat(EMAIL_MAX_LENGTH + 1 - 10)}@ecole.rdc`;
    expect(tropLongue.length).toBeGreaterThan(EMAIL_MAX_LENGTH);
    expect(validateEmail(tropLongue)).toBe(
      "L'adresse e-mail est trop longue (254 caractères maximum).",
    );
  });

  it("refuse les formats invalides", () => {
    for (const invalide of [
      "pas-un-email",
      "a@b@c.rdc",
      "@ecole.rdc",
      "eleve@",
      ".eleve@ecole.rdc",
      "eleve.@ecole.rdc",
      "ele..ve@ecole.rdc",
      "eleve vein@ecole.rdc",
      "eleve@ecole",
      "eleve@.ecole.rdc",
      "eleve@ecole.rdc.",
      "eleve@ecole..rdc",
      "eleve@ecole .rdc",
    ]) {
      expect(validateEmail(invalide), invalide).toBe(
        "L'adresse e-mail n'est pas valide.",
      );
    }
  });
});
