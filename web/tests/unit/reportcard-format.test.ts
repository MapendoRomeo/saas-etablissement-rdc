import { describe, expect, it } from "vitest";
import {
  absences,
  court,
  manques,
  ordinal,
  place,
  uneDecimale,
} from "@/features/reportcard/format";

describe("nombres du bulletin", () => {
  it("arrondit comme le PDF, une seule fois et au plus proche", () => {
    // En virgule flottante, 73.85 vaut 73,8499… et donnerait 73,8.
    expect(uneDecimale("73.85")).toBe("73,9");
    expect(uneDecimale("73.8499999999")).toBe("73,8");
    expect(uneDecimale("49.9999999999999999")).toBe("50,0");
    expect(uneDecimale("8")).toBe("8,0");
    expect(uneDecimale("1250")).toBe("1250,0");
    expect(uneDecimale(null)).toBe("—");
  });

  it("écrit maxima et coefficients sans décimale inutile", () => {
    expect(court("40.00")).toBe("40");
    expect(court("1.50")).toBe("1,5");
  });

  it("accorde la place, les absences et les manques", () => {
    expect([ordinal(1, "F"), ordinal(1, "M"), ordinal(7)]).toEqual([
      "1re",
      "1er",
      "7e",
    ]);
    expect(place(7, 42)).toBe("7e / 42");
    expect(place(null, 42)).toBe("—");
    expect(absences({ absent: 1, justified: 3, late: 2, calls: 80 })).toEqual({
      titre: "Absences",
      texte: "3 justifiées, 1 non justifiée, 2 retards",
    });
    // Sans appel validé, « 0 absence » serait un faux renseignement.
    expect(absences({ absent: 0, justified: 0, late: 0, calls: 0 })).toEqual({
      titre: "Absences",
      texte: "Non suivies",
    });
    expect(manques({ missing_marks: 1, ungraded_subjects: 2 })).toBe(
      "1 note manquante, 2 cours sans note",
    );
  });

  it("dit « cours manqués » quand l'école n'appelle que ses cours, comme le PDF", () => {
    const cours = { absent: 5, justified: 1, late: 0, calls: 40 };
    expect(
      absences({ ...cours, absent_lessons: 5, justified_lessons: 1 }),
    ).toEqual({
      titre: "Cours manqués",
      texte: "1 justifié, 5 non justifiés, 0 retard",
    });
    // Des journées et des cours : la part des cours est dite.
    expect(absences({ ...cours, absent_lessons: 3 })).toEqual({
      titre: "Absences",
      texte: "1 justifiée, 5 non justifiées dont 3 cours, 0 retard",
    });
  });
});
