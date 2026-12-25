"use client";

/** Semaine publiée d'un enseignant, d'une salle ou du compte connecté. */

import * as React from "react";
import { BoutonImprimer } from "@/components/patterns/apercu-document";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { CoursAffiche, resumeDuCours, type AngleVue } from "./cours-affiche";
import { GrilleSemaine } from "./grille-semaine";
import { FeuilleImprimee } from "./impression";
import { ProchainCours } from "./prochain-cours";
import { coursParCreneau } from "./semaine";
import type { VueRessource } from "./types";
import { heures } from "./volumes";

export function VueDeRessource({
  chemin,
  annee,
  angle,
  titre,
  parent,
  vide,
  selecteur,
  prochain = false,
}: {
  chemin: string;
  annee: string;
  angle: AngleVue;
  titre: string;
  parent: { href: string; libelle: string } | null;
  vide: string;
  selecteur: React.ReactNode;
  /** Met en avant le cours du moment : la semaine du compte connecté. */
  prochain?: boolean;
}) {
  const lecture = useLecture<VueRessource>(chemin, {
    parametres: { year_id: annee },
  });
  const vue = lecture.data;
  const mention = vue
    ? [
        vue.academic_year.name,
        vue.planned_hours && vue.entries.length > 0
          ? `${heures(vue.planned_hours)} par semaine`
          : null,
        vue.published_at ? `Publié le ${formatDate(vue.published_at)}` : null,
      ]
    : [];
  return (
    <>
      <EntetePage
        titre={titre}
        parent={parent}
        contexte={mention}
        actions={vue && vue.entries.length > 0 ? <BoutonImprimer /> : null}
      />
      {selecteur}
      <EtatLecture
        lecture={lecture}
        titreErreur="L'emploi du temps n'a pas pu être chargé."
        chargement={
          <SkeletonTable rows={8} label="Chargement de l'emploi du temps…" />
        }
        estVide={(donnees) => donnees.entries.length === 0}
        vide={<EmptyState title={vide} />}
      >
        {(donnees) => {
          const planifies = coursParCreneau(donnees.entries);
          return (
            <>
              <FeuilleImprimee
                titre={titre}
                mention={mention.filter(Boolean).join(" · ")}
              />
              {prochain ? <ProchainCours cours={donnees.entries} /> : null}
              <GrilleSemaine
                legende={`Emploi du temps : ${titre}`}
                creneaux={donnees.slots}
                contenu={(creneau) => {
                  const cours = planifies.get(creneau.id);
                  return cours ? (
                    <CoursAffiche cours={cours} angle={angle} />
                  ) : null;
                }}
                description={(creneau) =>
                  resumeDuCours(planifies.get(creneau.id), angle)
                }
              />
            </>
          );
        }}
      </EtatLecture>
    </>
  );
}
