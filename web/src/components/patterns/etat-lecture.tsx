"use client";

import * as React from "react";
import { TriangleAlert } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import type { ErreurApi } from "@/lib/api/requetes";
import { formatTime } from "@/lib/format";

/** Le sous-ensemble de `useLecture` dont l'affichage a besoin. */
export type LectureAffichable<T> = {
  data: T | undefined;
  error: ErreurApi | null;
  isPending: boolean;
  /** Date de la dernière lecture réussie, en millisecondes. */
  dataUpdatedAt?: number;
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
 * Les données restent à l'écran quand leur relecture échoue ; cette ligne dit
 * qu'elles ne sont plus à jour.
 */
export function RelectureEchouee({
  lecture,
}: {
  lecture: Omit<LectureAffichable<unknown>, "isPending">;
}) {
  if (!lecture.error || lecture.data === undefined) return null;
  return (
    <p
      role="status"
      className="flex flex-wrap items-center gap-x-2 gap-y-1 text-small text-alerte"
    >
      <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
      <span>
        L&apos;actualisation a échoué
        {lecture.dataUpdatedAt
          ? ` : informations de ${formatTime(new Date(lecture.dataUpdatedAt))}.`
          : "."}
      </span>
      <button
        type="button"
        onClick={() => void lecture.refetch()}
        className="min-h-11 rounded-md font-semibold underline underline-offset-3 md:min-h-6"
      >
        Réessayer
      </button>
    </p>
  );
}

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
    return (
      <>
        <RelectureEchouee lecture={lecture} />
        {vide && estVide?.(lecture.data) ? vide : children(lecture.data)}
      </>
    );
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
