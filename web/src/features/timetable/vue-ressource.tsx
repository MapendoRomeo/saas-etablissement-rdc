"use client";

/** Semaine publiée d'un enseignant, d'une salle ou du compte connecté. */

import * as React from "react";
import { BoutonImprimer } from "@/components/patterns/apercu-document";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { EntetePage, SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { lienAppelDuCours } from "@/features/attendance/liens";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { CoursAffiche, resumeDuCours, type AngleVue } from "./cours-affiche";
import { GrilleSemaine } from "./grille-semaine";
import { FeuilleImprimee } from "./impression";
import { useMaintenant } from "./maintenant";
import { ProchainCours } from "./prochain-cours";
import { coursParCreneau, nomJour } from "./semaine";
import type { CoursPlanifie, VueRessource } from "./types";
import { heures } from "./volumes";

/** Absents de sa grille tant qu'un remplaçant les assure : ils se lisent dessous. */
function CoursConfies({ cours }: { cours: readonly CoursPlanifie[] }) {
  if (cours.length === 0) return null;
  return (
    <SectionPage titre="Assurés par un remplaçant">
      <ul className="flex flex-col">
        {cours.map((seance) => (
          <li
            key={seance.id}
            className="flex flex-wrap justify-between gap-x-6 gap-y-0.5 border-b border-separateur py-2.5 text-small last:border-b-0"
          >
            <span>
              <span className="font-medium">{seance.class.display_name}</span>,{" "}
              {seance.subject.name}, {nomJour(seance.day_of_week).toLowerCase()}{" "}
              à {seance.start_time}
            </span>
            <span className="text-texte-2">
              {seance.teacher.display_name}
              {seance.replaces
                ? ` jusqu'au ${formatDate(seance.replaces.until)}`
                : ""}
            </span>
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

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
  /**
   * La semaine du compte connecté : son cours du moment est mis en avant, et
   * ceux d'aujourd'hui mènent à leur appel.
   */
  prochain?: boolean;
}) {
  const { jour } = useMaintenant();
  const { peut } = usePermissions();
  const appelable = prochain && peut("attendance.create");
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
        estVide={({ entries, replaced_entries }) =>
          entries.length + (replaced_entries?.length ?? 0) === 0
        }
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
                    <CoursAffiche
                      cours={cours}
                      angle={angle}
                      lienAppel={
                        appelable && cours.day_of_week === jour
                          ? lienAppelDuCours(cours.class.id, cours.slot_id)
                          : undefined
                      }
                    />
                  ) : null;
                }}
                description={(creneau) =>
                  resumeDuCours(planifies.get(creneau.id), angle)
                }
              />
              <CoursConfies cours={donnees.replaced_entries ?? []} />
            </>
          );
        }}
      </EtatLecture>
    </>
  );
}
