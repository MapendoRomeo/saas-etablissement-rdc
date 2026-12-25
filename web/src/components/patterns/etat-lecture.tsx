"use client";

import * as React from "react";
import { ErrorState } from "@/components/patterns/error-state";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import type { ErreurApi } from "@/lib/api/requetes";

/** Le sous-ensemble de `useLecture` dont l'affichage a besoin. */
export type LectureAffichable<T> = {
  data: T | undefined;
  error: ErreurApi | null;
  isPending: boolean;
  refetch: () => unknown;
};

export type EtatLectureProps<T> = {
  lecture: LectureAffichable<T>;
  /** Squelette fidèle à la structure attendue. */
  chargement?: React.ReactNode;
  /** Titre de l'échec (« Les élèves n'ont pas pu être chargés. »). */
  titreErreur?: string;
  /** Rend l'état vide si `estVide` est vrai. */
  vide?: React.ReactNode;
  estVide?: (donnees: T) => boolean;
  children: (donnees: T) => React.ReactNode;
};

/**
 * Affiche une lecture dans tous ses états : squelette, erreur avec référence
 * et nouvel essai, vide, données. Si une relecture échoue, les données déjà
 * affichées restent à l'écran.
 */
export function EtatLecture<T>({
  lecture,
  chargement = <SkeletonTable />,
  titreErreur = "Le contenu n'a pas pu être chargé.",
  vide,
  estVide,
  children,
}: EtatLectureProps<T>) {
  if (lecture.data !== undefined) {
    if (vide && estVide?.(lecture.data)) return vide;
    return children(lecture.data);
  }
  if (lecture.error) {
    return (
      <ErrorState
        title={titreErreur}
        description={lecture.error.message}
        requestId={lecture.error.requestId}
        onRetry={
          lecture.error.statut === 403 || lecture.error.statut === 404
            ? undefined
            : () => void lecture.refetch()
        }
      />
    );
  }
  return chargement;
}
