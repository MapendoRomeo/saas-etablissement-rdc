import { describe, expect, it } from "vitest";
import {
  TYPES_PORTEE,
  decrirePortee,
  estIdentifiantUuid,
  estTypePortee,
  libellePortee,
  normaliserPortees,
  trierPortees,
} from "@/lib/roles/portee";

/**
 * Portées contextuelles des rôles personnalisés (US-03-03, FR-IAM-008,
 * FR-IAM-014) : validation des types et identifiants, normalisation et
 * résumé humain des cibles. Module pur, aucune dépendance réseau.
 */

const ID_A = "0195f0a0-0000-7000-8000-0000000000a1";
const ID_B = "0195f0a0-0000-7000-8000-0000000000a2";

describe("portee des rôles — validation", () => {
  it("reconnaît les six types de portée autorisés", () => {
    expect(TYPES_PORTEE).toEqual([
      "school",
      "campus",
      "education_level",
      "grade",
      "section",
      "class",
    ]);
    for (const type of TYPES_PORTEE) {
      expect(estTypePortee(type)).toBe(true);
    }
    for (const refuse of ["tenant", "subject", "Grade", "", null, 12]) {
      expect(estTypePortee(refuse)).toBe(false);
    }
  });

  it("valide les identifiants UUID", () => {
    expect(estIdentifiantUuid(ID_A)).toBe(true);
    expect(estIdentifiantUuid("pas-un-uuid")).toBe(false);
    expect(estIdentifiantUuid("")).toBe(false);
  });

  it("normalise, trie et rejette les portées mal formées", () => {
    expect(normaliserPortees(null)).toBeNull();
    expect(normaliserPortees("grade")).toBeNull();
    expect(normaliserPortees([{ type: "subject", id: null }])).toBeNull();
    expect(normaliserPortees([{ type: "grade", id: "x" }])).toBeNull();
    expect(
      normaliserPortees([
        { type: "grade", id: null },
        { type: "grade", id: null },
      ]),
    ).toBeNull();

    expect(normaliserPortees([])).toEqual([]);
    expect(
      normaliserPortees([
        { type: "class", id: ID_B },
        { type: "grade", id: null },
        { type: "campus", id: ID_A },
      ]),
    ).toEqual([
      { type: "campus", id: ID_A },
      { type: "grade", id: null },
      { type: "class", id: ID_B },
    ]);
    expect(normaliserPortees([{ type: "school" }])).toEqual([
      { type: "school", id: null },
    ]);
  });
});

describe("portee des rôles — résumé humain", () => {
  it("décrit la portée Établissement ou les cibles triées", () => {
    expect(decrirePortee([])).toBe("Établissement");
    expect(decrirePortee([{ type: "campus", id: ID_A }])).toBe(
      `Campus (${ID_A})`,
    );
    expect(
      decrirePortee([
        { type: "class", id: null },
        { type: "grade", id: ID_B },
        { type: "school", id: null },
      ]),
    ).toBe(`École, Grade (${ID_B}), Classe`);
  });

  it("libelle une cible avec ou sans identifiant", () => {
    expect(libellePortee({ type: "education_level", id: null })).toBe("Niveau");
    expect(libellePortee({ type: "section", id: ID_B })).toBe(
      `Section (${ID_B})`,
    );
  });

  it("trie sans muter la liste d'origine", () => {
    const origine = [
      { type: "class" as const, id: null },
      { type: "campus" as const, id: null },
    ];
    const trie = trierPortees(origine);
    expect(trie.map((portee) => portee.type)).toEqual(["campus", "class"]);
    expect(origine.map((portee) => portee.type)).toEqual(["class", "campus"]);
  });
});
