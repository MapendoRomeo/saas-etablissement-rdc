"use client";

/** Référentiels des autres modules, utiles aux filtres et formulaires. */

import * as React from "react";
import { useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import type { ClasseRef, Niveau, Reference } from "@/features/finance/types";

type Option = { valeur: string; libelle: string };

type Element = { id: string; name: string; active: boolean };

/** Ce que les finances lisent de `GET /academics/structure`. */
type Structure = {
  levels: { code: Niveau; name: string; cycles: { grades: Element[] }[] }[];
  sections: Element[];
};

/** Ce que les finances lisent de `GET /academics/classes`. */
export type ClasseSituee = ClasseRef & {
  level_code: Niveau;
  grade: Reference;
  section: Reference;
  campus: Reference;
};

/** Classes de l'année, pour un filtre ou un choix. */
export function useClasses(anneeId: string | undefined) {
  const { peut } = usePermissions();
  const lecture = useLecture<{ items: ClasseSituee[] }>(
    anneeId && peut("academic.class.read") ? "/academics/classes" : null,
    { parametres: { year_id: anneeId }, fraicheur: 5 * 60_000 },
  );
  const options = React.useMemo<Option[]>(
    () =>
      (lecture.data?.items ?? []).map((classe) => ({
        valeur: classe.id,
        libelle: classe.display_name,
      })),
    [lecture.data],
  );
  return { lecture, options };
}

/** Niveaux ouverts, grades et sections actifs de l'établissement. */
export function useStructure() {
  const { peut } = usePermissions();
  const lecture = useLecture<Structure>(
    peut("academic.class.read") ? "/academics/structure" : null,
    { fraicheur: 5 * 60_000 },
  );
  return React.useMemo(() => {
    const { levels = [], sections = [] } = lecture.data ?? {};
    const enOptions = (elements: Element[]) =>
      elements
        .filter((element) => element.active)
        .map<Option>(({ id, name }) => ({ valeur: id, libelle: name }));
    return {
      lecture,
      niveaux: levels
        .filter(({ cycles }) => cycles.length > 0)
        .map<Option>(({ code, name }) => ({ valeur: code, libelle: name })),
      grades: enOptions(
        levels.flatMap(({ cycles }) => cycles.flatMap(({ grades }) => grades)),
      ),
      sections: enOptions(sections),
    };
  }, [lecture]);
}
