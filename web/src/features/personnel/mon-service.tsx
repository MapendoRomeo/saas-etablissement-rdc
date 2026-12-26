"use client";

/** « Mon service » (UC-TCH-004) : les classes, les cours et les heures de l'enseignant. */

import Link from "next/link";
import { CalendarClock, CircleSlash } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM, Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { NomMatiere } from "@/features/academic/couleurs";
import { heures, periode } from "@/features/personnel/libelles";
import {
  Bilan,
  ListeRemplacements,
} from "@/features/personnel/section-charge";
import type { Charge } from "@/features/personnel/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";

export function EcranMonService() {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const lecture = useLecture<Charge>(annee ? "/staff/me/workload" : null, {
    parametres: { year_id: annee?.id },
  });
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Mon service"
        parent={{ href: "/compte", libelle: "Mon compte" }}
        contexte={annee ? `Année ${annee.name}` : undefined}
        actions={
          peut("timetable.read") ? (
            <Button asChild variant="secondary">
              <Link href="/emploi-du-temps">Mon emploi du temps</Link>
            </Button>
          ) : null
        }
      />
      {!annee ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Vos cours s'afficheront dès son ouverture."
        />
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="Votre service n'a pas pu être chargé."
          chargement={<SkeletonTable rows={4} columns={3} />}
          estVide={({ courses, homerooms, replacements }) =>
            courses.length + homerooms.length + replacements.length === 0
          }
          vide={
            <EmptyState
              title="Aucun cours ni aucune classe ne vous est confié cette année."
              description="La direction les attribue dans les affectations."
            />
          }
        >
          {(charge) => (
            <>
              <Bilan charge={charge} />
              {charge.replacements.length > 0 ? (
                <SectionPage titre="Remplacements">
                  <ListeRemplacements remplacements={charge.replacements} />
                </SectionPage>
              ) : null}
              {charge.homerooms.length > 0 ? (
                <SectionPage titre="Titulaire de">
                  <ul className="flex flex-col">
                    {charge.homerooms.map((titulariat) => (
                      <li
                        key={titulariat.assignment_id}
                        className="flex min-h-11 flex-wrap items-center justify-between gap-x-4 border-b border-separateur text-small last:border-b-0"
                      >
                        <span className="font-medium">
                          {titulariat.class.display_name}
                        </span>
                        <span className="text-texte-2">
                          {periode(titulariat.start_date, titulariat.end_date)}
                        </span>
                      </li>
                    ))}
                  </ul>
                </SectionPage>
              ) : null}
              {charge.courses.length > 0 ? (
                <SectionPage titre="Cours">
                  <Tableau
                    legende="Mes cours"
                    className={SOUS_LE_NOM}
                    lignes={charge.courses}
                    cle={(cours) => cours.assignment_id}
                    colonnes={[
                      {
                        cle: "subject",
                        titre: "Matière",
                        rendu: (cours) => (
                          <NomMatiere nom={cours.subject.name} />
                        ),
                      },
                      {
                        cle: "class",
                        titre: "Classe",
                        rendu: (cours) => cours.class.display_name,
                      },
                      {
                        cle: "start_date",
                        titre: "Dates",
                        secondaire: true,
                        mobile: "masquee",
                        rendu: (cours) =>
                          cours.status === "suspended" ? (
                            <Statut ton="warning" icone={CircleSlash}>
                              Suspendu
                            </Statut>
                          ) : cours.status === "planned" ? (
                            <Statut ton="info" icone={CalendarClock}>
                              À partir du {formatDate(cours.start_date)}
                            </Statut>
                          ) : (
                            periode(cours.start_date, cours.end_date)
                          ),
                      },
                      {
                        cle: "planned_hours",
                        titre: "Emploi du temps",
                        alignement: "droite",
                        rendu: (cours) => heures(cours.planned_hours),
                      },
                      {
                        cle: "weekly_hours",
                        titre: "Confiées",
                        alignement: "droite",
                        mobile: "valeur",
                        rendu: (cours) => heures(cours.weekly_hours),
                      },
                    ]}
                  />
                </SectionPage>
              ) : null}
            </>
          )}
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
