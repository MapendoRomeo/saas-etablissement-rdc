"use client";

/** Lectures partagées par les écrans élèves, familles et inscriptions. */

import * as React from "react";
import { useLecture } from "@/lib/api/requetes";
import { useAnnee, usePermissions, useSession } from "@/lib/session";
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

/**
 * Importer un fichier crée et inscrit des élèves dans toute l'école : un rôle
 * limité à certaines classes ne le peut pas, même s'il en inscrit un à la main.
 */
export function usePeutImporter(): boolean {
  const { peutTout } = usePermissions();
  const { is_owner, limited_permissions: limitees = [] } = useSession();
  const requises = ["student.create", "enrollment.create"];
  return (
    peutTout(requises) &&
    (is_owner || !requises.some((code) => limitees.includes(code)))
  );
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

/** Catégories proposées, et celle que l'élève porte déjà, même désactivée depuis. */
export function useCategories(portee?: string): Categorie[] {
  const { data } = useLecture<{ items: Categorie[] }>("/students/categories", {
    fraicheur: 5 * 60_000,
  });
  return React.useMemo(
    () =>
      (data?.items ?? []).filter(({ active, id }) => active || id === portee),
    [data, portee],
  );
}
