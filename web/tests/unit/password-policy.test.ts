import { describe, expect, it } from "vitest";
import {
  MAX_PASSWORD_LENGTH,
  MIN_PASSWORD_LENGTH,
  PASSWORD_RULES_HELP,
  passwordStrength,
  validatePassword,
} from "@/lib/password-policy";

describe("Politique de mot de passe (miroir du backend)", () => {
  it("accepte un mot de passe de 12 caractères avec lettre et chiffre", () => {
    expect(validatePassword("Abcdefgh1234")).toEqual([]);
    expect(PASSWORD_RULES_HELP).toContain(String(MIN_PASSWORD_LENGTH));
  });

  it("refuse un mot de passe plus court que le minimum", () => {
    const violations = validatePassword("Abcdefgh123");
    expect(violations).toContain(
      `Le mot de passe doit contenir au moins ${MIN_PASSWORD_LENGTH} caractères.`,
    );
  });

  it("exige au moins une lettre et un chiffre", () => {
    const sansLettre = validatePassword("123456789012");
    expect(sansLettre).toEqual([
      "Le mot de passe doit contenir au moins une lettre.",
    ]);

    const sansChiffre = validatePassword("abcdefghijkl");
    expect(sansChiffre).toEqual([
      "Le mot de passe doit contenir au moins un chiffre.",
    ]);
  });

  it("cumule toutes les violations d'un mot de passe vide", () => {
    expect(validatePassword("")).toEqual([
      `Le mot de passe doit contenir au moins ${MIN_PASSWORD_LENGTH} caractères.`,
      "Le mot de passe doit contenir au moins une lettre.",
      "Le mot de passe doit contenir au moins un chiffre.",
    ]);
  });

  it("refuse un mot de passe au-delà du maximum", () => {
    const tropLong = `A1${"a".repeat(MAX_PASSWORD_LENGTH)}`;
    expect(validatePassword(tropLong)).toContain(
      `Le mot de passe ne doit pas dépasser ${MAX_PASSWORD_LENGTH} caractères.`,
    );
  });

  it("compte les caractères Unicode comme le backend", () => {
    // 12 caractères accentués (24 octets UTF-8) : doit être accepté.
    expect(validatePassword("éééééééééé12")).toEqual([]);
  });

  it("indique une force croissante du mot de passe", () => {
    expect(passwordStrength("")).toBeNull();
    expect(passwordStrength("court1")).toBe("faible");
    expect(passwordStrength("MotDePasse2026")).toBe("moyenne");
    expect(passwordStrength("MotDePasseLong2026!")).toBe("forte");
  });
});
