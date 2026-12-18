import { describe, expect, it } from "vitest";
import {
  formatAmount,
  formatDate,
  formatGrade,
  formatLongDate,
  formatPercent,
  formatTime,
  getDateRangeError,
  getGradeError,
  parseLocalizedNumber,
} from "@/lib/format";

/** Normalise les espaces insécables produits par Intl (U+00A0, U+202F). */
const normalizeSpaces = (value: string) =>
  value.replace(/[  \s]/g, " ");

describe("formats officiels (UX § 12.3)", () => {
  it("formate les dates dans le fuseau Africa/Kinshasa", () => {
    const instant = "2026-10-17T07:42:00Z";
    expect(formatDate(instant)).toBe("17/10/2026");
    expect(formatLongDate(instant)).toBe("17 octobre 2026");
    expect(formatTime(instant)).toBe("08:42");
  });

  it("formate les montants avec devise explicite et deux décimales", () => {
    expect(normalizeSpaces(formatAmount(1200, "USD"))).toBe("1 200,00 USD");
    expect(normalizeSpaces(formatAmount("1710000", "CDF"))).toBe(
      "1 710 000,00 CDF",
    );
  });

  it("formate les pourcentages et les notes", () => {
    expect(normalizeSpaces(formatPercent(70.5))).toBe("70,5 %");
    expect(normalizeSpaces(formatGrade(14.5))).toBe("14,5 / 20");
    expect(normalizeSpaces(formatGrade(12, 10))).toBe("12 / 10");
  });
});

describe("parseLocalizedNumber", () => {
  it("accepte la virgule et le point comme séparateur décimal", () => {
    expect(parseLocalizedNumber("14,5")).toBe(14.5);
    expect(parseLocalizedNumber("14.5")).toBe(14.5);
    expect(parseLocalizedNumber(" 1 200,00 ")).toBe(1200);
    expect(parseLocalizedNumber("-5")).toBe(-5);
  });

  it("retourne null pour une saisie invalide", () => {
    expect(parseLocalizedNumber("")).toBeNull();
    expect(parseLocalizedNumber("abc")).toBeNull();
    expect(parseLocalizedNumber("1,2,3")).toBeNull();
  });
});

describe("getGradeError", () => {
  it("accepte une note dans le barème", () => {
    expect(getGradeError("14,5")).toBeNull();
    expect(getGradeError("14.5")).toBeNull();
    expect(getGradeError("0")).toBeNull();
    expect(getGradeError("20")).toBeNull();
    expect(getGradeError("")).toBeNull();
  });

  it("refuse une note hors barème avec le message de l'UX", () => {
    expect(getGradeError("20,5")).toBe(
      "La note doit être comprise entre 0 et 20.",
    );
    expect(getGradeError("-1")).toBe(
      "La note doit être comprise entre 0 et 20.",
    );
    expect(getGradeError("abc")).toBe(
      "La note doit être comprise entre 0 et 20.",
    );
    expect(getGradeError("11", 10)).toBe(
      "La note doit être comprise entre 0 et 10.",
    );
  });
});

describe("getDateRangeError", () => {
  it("exige une date de fin postérieure à la date de début", () => {
    expect(getDateRangeError("2026-10-17", "2026-10-18")).toBeNull();
    expect(getDateRangeError("2026-10-17", "2026-10-17")).toBe(
      "La date de fin doit être postérieure à la date de début.",
    );
    expect(getDateRangeError("2026-10-17", "2026-10-16")).toBe(
      "La date de fin doit être postérieure à la date de début.",
    );
    expect(getDateRangeError(null, "2026-10-16")).toBeNull();
  });
});
