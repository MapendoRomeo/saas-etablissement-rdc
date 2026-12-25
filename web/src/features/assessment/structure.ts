"use client";

import { useLecture } from "@/lib/api/requetes";

type Section = { id: string; name: string; active: boolean };

/** Ce que la notation lit de `GET /academics/structure`. */
type StructureApi = {
  levels: {
    cycles: {
      grades: {
        id: string;
        name: string;
        active: boolean;
        section_ids: string[];
      }[];
    }[];
  }[];
  sections: Section[];
};

export type GradeNotation = {
  id: string;
  name: string;
  sections: { id: string; name: string }[];
};

/** Grades actifs et leurs sections, dans l'ordre de la scolarité. */
export function useGrades() {
  const lecture = useLecture<StructureApi>("/academics/structure", {
    fraicheur: 5 * 60_000,
  });
  const sections = (lecture.data?.sections ?? []).filter((s) => s.active);
  const grades: GradeNotation[] = (lecture.data?.levels ?? [])
    .flatMap((niveau) => niveau.cycles.flatMap((cycle) => cycle.grades))
    .filter((grade) => grade.active)
    .map((grade) => ({
      id: grade.id,
      name: grade.name,
      sections: sections.filter((s) => grade.section_ids.includes(s.id)),
    }));
  return { lecture, grades };
}
