"use client";

import { Archive } from "lucide-react";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import {
  CHEMIN_ECOLES_FERMEES,
  PAGE_ECOLE_FERMEE,
  libelleEcoleFermee,
  type EcoleFermee,
} from "@/features/donnees-ecole/types";
import { useLecture } from "@/lib/api/requetes";

/**
 * Dans « Mon compte » : qui travaille dans une école ouverte et possède aussi une école
 * fermée ne passe pas par la connexion pour en reprendre les données. Sans école
 * fermée, le cas de presque tous, rien ne s'affiche.
 */
export function MesEcolesFermees() {
  const { data } = useLecture<{ items: EcoleFermee[] }>(CHEMIN_ECOLES_FERMEES);
  if (!data?.items.length) return null;
  return (
    <ListeGroupee
      titre="Mes écoles fermées"
      aide="Vous en êtes propriétaire : vous pouvez en reprendre les données."
    >
      {data.items.map(({ tenant_id, tenant_name, status }) => (
        <LigneListe
          key={tenant_id}
          icone={Archive}
          titre={tenant_name}
          detail={libelleEcoleFermee(status)}
          href={`${PAGE_ECOLE_FERMEE}?depuis=compte&ecole=${tenant_id}`}
        />
      ))}
    </ListeGroupee>
  );
}
