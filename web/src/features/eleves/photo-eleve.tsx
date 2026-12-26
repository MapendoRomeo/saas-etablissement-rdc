"use client";

import * as React from "react";
import { Initiales } from "@/components/patterns/initiales";
import { urlApi } from "@/lib/api/client";
import { useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

const TAILLES = { sm: "size-7", md: "size-9", lg: "size-16" } as const;

/**
 * Version de la photo de chaque élève d'une classe, pour une liste qui ne la rend
 * pas elle-même (l'appel). Sans elle, la liste garde les initiales : un échec ne
 * gêne personne et ne s'annonce donc pas.
 */
export function usePhotosDeClasse(classe: string): ReadonlyMap<string, string> {
  const { peut } = usePermissions();
  const { data } = useLecture<{
    items: { student_id: string; photo_version: string }[];
  }>(peut("student.read") ? "/students/photos" : null, {
    parametres: { class_id: classe },
  });
  return React.useMemo(
    () => new Map(data?.items.map((p) => [p.student_id, p.photo_version])),
    [data],
  );
}

export type PhotoEleveProps = {
  id: string;
  nom: string;
  /** Change avec la photo ; absente ou `null` : l'élève n'en a pas. */
  version?: string | null;
  taille?: keyof typeof TAILLES;
  className?: string;
};

/**
 * Photo d'un élève (FR-STD-001), facultative : sans elle, ses initiales. Le nom
 * est toujours écrit à côté, l'image ne se lit donc pas à voix haute.
 */
export function PhotoEleve({
  id,
  nom,
  version,
  taille = "md",
  className,
}: PhotoEleveProps) {
  const [illisible, setIllisible] = React.useState<string | null>(null);
  if (!version || illisible === version) {
    return <Initiales nom={nom} taille={taille} className={className} />;
  }
  return (
    // eslint-disable-next-line @next/next/no-img-element -- lue avec la session
    <img
      src={urlApi(`/students/${id}/photo`, { v: version })}
      alt=""
      loading="lazy"
      decoding="async"
      onError={() => setIllisible(version)}
      className={cn(
        "shrink-0 rounded-full bg-structure object-cover",
        TAILLES[taille],
        className,
      )}
    />
  );
}
