"use client";

/** Classes de l'année de travail (UX-ACD-01) : effectif, titulaire, cours. */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Archive, Lock, Plus, TriangleAlert, X } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  ChampRechercheListe,
  MenuFiltre,
} from "@/components/patterns/liste";
import { Initiales } from "@/components/patterns/initiales";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonCards } from "@/components/patterns/skeleton-cards";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { correspond, useFiltresUrl } from "@/features/academic/filtres-url";
import { FormulaireClasse } from "@/features/academic/formulaire-classe";
import { JaugeClasse, TuileClasse } from "@/features/academic/tuile-classe";
import {
  NOMS_NIVEAUX,
  STATUTS_CLASSE,
  compter,
  gradesDe,
  type Classe,
  type CodeNiveau,
  type Liste,
  type Structure,
} from "@/features/academic/types";
import { useLecture } from "@/lib/api/requetes";
import { pageExiste } from "@/lib/navigation/plan";
import { SiPermission, useAnnee } from "@/lib/session";

export function StatutClasse({ classe }: { classe: Classe }) {
  if (classe.status === "archived") {
    return (
      <Statut ton="neutral" icone={Archive}>
        {STATUTS_CLASSE.archived}
      </Statut>
    );
  }
  if (classe.status === "locked") {
    return (
      <Statut ton="info" icone={Lock}>
        {STATUTS_CLASSE.locked}
      </Statut>
    );
  }
  return <Statut>{STATUTS_CLASSE[classe.status]}</Statut>;
}

/** « 28 / 40 » et sa jauge, avec un signal quand la capacité est dépassée. */
function Effectif({ classe }: { classe: Classe }) {
  const { student_count: inscrits, capacity: places } = classe;
  if (places === null) return inscrits;
  return (
    <span className="inline-flex items-center gap-3">
      {inscrits > places ? (
        <TriangleAlert
          aria-label="Capacité dépassée"
          className="size-4 text-alerte"
        />
      ) : null}
      <JaugeClasse
        classe={classe}
        className="hidden h-2 w-28 text-action lg:flex"
      />
      <span className="min-w-14">
        <span className="font-semibold">{inscrits}</span>
        <span className="text-texte-2"> / {places}</span>
      </span>
    </span>
  );
}

const COLONNES: readonly Colonne<Classe>[] = [
  {
    cle: "display_name",
    titre: "Classe",
    triable: true,
    rendu: (c) => c.display_name,
  },
  {
    cle: "homeroom_teacher",
    titre: "Titulaire",
    triable: true,
    rendu: (c) =>
      c.homeroom_teacher ? (
        <span className="inline-flex items-center gap-2.5">
          <Initiales
            nom={c.homeroom_teacher.display_name}
            taille="sm"
            className="max-md:hidden"
          />
          {c.homeroom_teacher.display_name}
        </span>
      ) : (
        <span className="text-texte-3">Sans titulaire</span>
      ),
  },
  {
    cle: "course_count",
    titre: "Cours",
    triable: true,
    alignement: "droite",
    secondaire: true,
    mobile: "masquee",
    rendu: (c) => c.course_count,
  },
  {
    cle: "status",
    titre: "Statut",
    triable: true,
    secondaire: true,
    mobile: "masquee",
    rendu: (c) => <StatutClasse classe={c} />,
  },
  {
    cle: "student_count",
    titre: "Élèves",
    triable: true,
    alignement: "droite",
    mobile: "valeur",
    rendu: (c) => <Effectif classe={c} />,
  },
];

/** Au-delà, une tuile par classe ferait défiler sans fin : un tableau. */
const TUILES_MAX = 24;

const NIVEAUX: readonly CodeNiveau[] = ["maternelle", "primaire", "secondaire"];

/** Classes par niveau d'enseignement, une tuile chacune. */
function TuilesClasses({
  legende,
  classes,
}: {
  legende: string;
  classes: readonly Classe[];
}) {
  return (
    <section aria-label={legende} className="flex flex-col gap-8">
      {NIVEAUX.map((niveau) => {
        const groupe = classes.filter(({ level_code }) => level_code === niveau);
        if (groupe.length === 0) return null;
        return (
          <div key={niveau} className="flex flex-col gap-3">
            <h2 className="text-title font-semibold">
              {NOMS_NIVEAUX[niveau]}{" "}
              <span className="font-medium text-texte-3">
                {compter(groupe.length, "classe")}
              </span>
            </h2>
            <ul className="grid gap-3 sm:grid-cols-[repeat(auto-fill,minmax(min(100%,16rem),1fr))]">
              {groupe.map((classe) => (
                <TuileClasse key={classe.id} classe={classe} />
              ))}
            </ul>
          </div>
        );
      })}
    </section>
  );
}

export function EcranClasses() {
  const router = useRouter();
  const { annee, lectureSeule } = useAnnee();
  const { lire, modifier, sort, tri, surTri } = useFiltresUrl();
  const [creation, setCreation] = React.useState(false);
  const grade = lire("grade_id");
  const recherche = lire("q");
  const archivees = lire("archivees") === "1";
  const lecture = useLecture<Liste<Classe>>(
    annee ? "/academics/classes" : null,
    {
      parametres: {
        year_id: annee?.id,
        status: archivees ? "archived" : undefined,
        sort,
      },
      garderPrecedent: true,
    },
  );
  const structure = useLecture<Structure>("/academics/structure");
  const chercher = React.useCallback(
    (q: string) => modifier({ q: q || null }),
    [modifier],
  );

  const toutes = lecture.data?.items ?? [];
  const classes = toutes.filter(
    (classe) =>
      (!grade || classe.grade.id === grade) &&
      correspond(classe.display_name, recherche),
  );
  const filtree = grade !== "" || recherche !== "";
  const effacer = () => modifier({ grade_id: null, q: null });
  const grades = structure.data ? gradesDe(structure.data) : [];

  const creer = lectureSeule ? null : (
    <SiPermission code="academic.class.manage">
      <Button onClick={() => setCreation(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Créer une classe
      </Button>
    </SiPermission>
  );

  if (!annee) {
    return (
      <CorpsPage>
        <EntetePage titre="Classes" />
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Les classes se créent dans une année scolaire."
          action={
            pageExiste("/configuration/annees") ? (
              <SiPermission code="academic.year.manage">
                <Button asChild>
                  <Link href="/configuration/annees">
                    Configurer l&apos;année scolaire
                  </Link>
                </Button>
              </SiPermission>
            ) : undefined
          }
        />
      </CorpsPage>
    );
  }

  const legende = `Classes de l'année ${annee.name}`;
  return (
    <CorpsPage>
      <EntetePage
        titre="Classes"
        precision={
          lecture.data
            ? compter(
                classes.reduce((total, c) => total + c.student_count, 0),
                "élève",
              )
            : undefined
        }
        contexte={[
          annee.name,
          archivees ? "Archivées" : null,
          lecture.data ? compter(classes.length, "classe") : null,
        ]}
        actions={creer}
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="Les classes n'ont pas pu être chargées."
        chargement={
          <SkeletonCards count={8} className="lg:grid-cols-4" />
        }
      >
        {() =>
          toutes.length === 0 && !filtree && !archivees ? (
            <EmptyState
              title={`Aucune classe en ${annee.name}.`}
              description={
                grades.length === 0
                  ? "Définissez d'abord les grades de l'école."
                  : "Créez une classe : ses cours obligatoires viennent de l'offre du grade."
              }
              action={
                grades.length === 0 && pageExiste("/configuration/structure") ? (
                  <SiPermission code="academic.structure.manage">
                    <Button variant="secondary" asChild>
                      <Link href="/configuration/structure">
                        Définir la structure
                      </Link>
                    </Button>
                  </SiPermission>
                ) : undefined
              }
            />
          ) : (
            <div className="flex flex-col gap-6">
              <div className="flex flex-wrap items-center gap-2">
                <ChampRechercheListe
                  valeur={recherche}
                  surChangement={chercher}
                  invite="Rechercher une classe"
                />
                <MenuFiltre
                  filtre={{
                    cle: "grade_id",
                    libelle: "Grade",
                    options: grades.map(({ id, name }) => ({
                      valeur: id,
                      libelle: name,
                    })),
                  }}
                  valeur={grade}
                  surChangement={(valeur) => modifier({ grade_id: valeur })}
                />
                {filtree ? (
                  <Button variant="ghost" onClick={effacer}>
                    <X aria-hidden="true" className="size-4" />
                    Effacer
                  </Button>
                ) : null}
                <Button
                  variant="ghost"
                  className="md:ml-auto"
                  onClick={() =>
                    modifier({ archivees: archivees ? null : "1" })
                  }
                >
                  {archivees
                    ? "Revenir aux classes ouvertes"
                    : "Voir les classes archivées"}
                </Button>
              </div>
              {classes.length === 0 ? (
                <EmptyState
                  title={
                    filtree
                      ? "Aucune classe ne correspond."
                      : "Aucune classe archivée cette année."
                  }
                  action={
                    filtree ? (
                      <Button variant="secondary" onClick={effacer}>
                        Effacer les filtres
                      </Button>
                    ) : undefined
                  }
                />
              ) : toutes.length <= TUILES_MAX ? (
                <TuilesClasses legende={legende} classes={classes} />
              ) : (
                <Tableau
                  legende={legende}
                  colonnes={COLONNES}
                  tri={tri}
                  surTri={surTri}
                  lignes={classes}
                  cle={(classe) => classe.id}
                  href={(classe) => `/scolarite/classes/${classe.id}`}
                />
              )}
            </div>
          )
        }
      </EtatLecture>
      <Sheet open={creation} onOpenChange={setCreation}>
        <SheetContent titre="Créer une classe" description={annee.name}>
          <FormulaireClasse
            anneeId={annee.id}
            surFin={(classe) => {
              setCreation(false);
              router.push(`/scolarite/classes/${classe.id}`);
            }}
            surAnnulation={() => setCreation(false)}
          />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
