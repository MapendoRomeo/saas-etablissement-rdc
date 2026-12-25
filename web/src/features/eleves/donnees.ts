"use client";

/** Lectures partagées par les écrans élèves, familles et inscriptions. */

import * as React from "react";
import { useLecture } from "@/lib/api/requetes";
import { useAnnee, usePermissions } from "@/lib/session";
import { pluriel } from "@/features/eleves/libelles";
import type { Categorie, Classe } from "@/features/eleves/types";

/** Relues après toute écriture sur un élève, un tuteur ou une inscription. */
export const LECTURES_ELEVES = [
  "/students",
  "/guardians",
  "/enrollments",
  "/academics/classes",
];

/** Classes d'une année ; par défaut, l'année de travail. */
export function useClasses(anneeId?: string | null) {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const cible = anneeId === undefined ? annee?.id : anneeId;
  const lecture = useLecture<{ items: Classe[] }>(
    cible && peut("academic.class.read") ? "/academics/classes" : null,
    { parametres: { year_id: cible } },
  );
  const classes = React.useMemo(
    () => lecture.data?.items ?? [],
    [lecture.data],
  );
  return { classes, lecture };
}

/** Choix d'une classe avec son effectif, pour repérer les classes pleines. */
export function optionsClasses(classes: readonly Classe[], sauf?: string) {
  return classes
    .filter((classe) => classe.status === "active" && classe.id !== sauf)
    .map((classe) => ({
      valeur: classe.id,
      libelle: `${classe.display_name} (${
        classe.capacity
          ? `${classe.student_count} sur ${classe.capacity}`
          : pluriel(classe.student_count, "élève", "élèves")
      })`,
    }));
}

export function useCategories(): Categorie[] {
  const { data } = useLecture<{ items: Categorie[] }>("/students/categories", {
    fraicheur: 5 * 60_000,
  });
  return React.useMemo(
    () => (data?.items ?? []).filter((categorie) => categorie.active),
    [data],
  );
}
