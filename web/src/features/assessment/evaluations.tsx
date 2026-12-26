"use client";

/** Évaluations par cours et période, et création (US-11-02). */

import * as React from "react";
import { useRouter } from "next/navigation";
import {
  CircleAlert,
  CircleDashed,
  Clock,
  NotebookPen,
  Plus,
  Send,
  Table2,
} from "lucide-react";
import { Avancement } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { FormulaireEvaluation } from "@/features/assessment/formulaire-evaluation";
import { PastilleMatiere, encreMatiere } from "@/features/assessment/matiere";
import type {
  ClasseRef,
  Cours,
  Evaluation,
  Liste,
} from "@/features/assessment/types";
import { MASQUEE, StatutPubliee } from "@/features/assessment/visibilite";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate, formatDecimal } from "@/lib/format";
import { useAnnee, usePermissions, useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

const COURS_FILTRABLES = 20;

/** Où en est l'évaluation, en un mot : une forme par étape, jamais la couleur seule. */
function EtatEvaluation({ evaluation }: { evaluation: Evaluation }) {
  if (evaluation.status === "published") {
    return <StatutPubliee evaluation={evaluation} />;
  }
  if (evaluation.missing_count === 0 && evaluation.entered_count > 0) {
    return (
      <Statut ton="info" icone={Send}>
        Prête à publier
      </Statut>
    );
  }
  if (evaluation.entered_count === 0) {
    return (
      <Statut ton="neutral" icone={CircleDashed}>
        À saisir
      </Statut>
    );
  }
  return (
    <Statut ton="warning" icone={Clock}>
      En cours
    </Statut>
  );
}

/** Les notes entrées sont pleines, les manquantes hachurées. */
function NotesEntrees({ evaluation }: { evaluation: Evaluation }) {
  const { entered_count: entrees, student_count: eleves, subject } = evaluation;
  return (
    <span className="flex items-center gap-3 md:justify-end">
      <span className={cn("hidden w-24 md:block", encreMatiere(subject.name))}>
        <Avancement
          fait={entrees}
          total={eleves}
          libelle={`${entrees} notes entrées sur ${eleves} élèves`}
          className="h-2"
        />
      </span>
      <span className="md:min-w-17">
        {entrees} sur {eleves}
      </span>
    </span>
  );
}

export function EcranEvaluations() {
  const router = useRouter();
  const session = useSession();
  const { peut } = usePermissions();
  const { annee, lectureSeule, estCourante } = useAnnee();
  const [creation, setCreation] = React.useState(false);
  const parametres = { year_id: annee?.id };
  const cours = useLecture<PageApi<Cours>>(
    annee ? "/assessment/courses" : null,
    { parametres: { ...parametres, page_size: COURS_FILTRABLES } },
  );
  const accessibles = cours.data?.items ?? [];
  // Un enseignant filtre par cours ; la direction, qui en voit des centaines,
  // par classe.
  const parClasse = (cours.data?.total ?? 0) > COURS_FILTRABLES;
  const classes = useLecture<Liste<ClasseRef>>(
    annee && parClasse && peut("academic.class.read")
      ? "/academics/classes"
      : null,
    { parametres },
  );
  const filtreCours = parClasse
    ? {
        cle: "class_id",
        libelle: "Classe",
        options: (classes.data?.items ?? []).map((c) => ({
          valeur: c.id,
          libelle: c.display_name,
        })),
      }
    : {
        cle: "class_subject_id",
        libelle: "Cours",
        options: accessibles.map((c) => ({
          valeur: c.class_subject_id,
          libelle: `${c.subject.name}, ${c.class.display_name}`,
        })),
      };
  const creables = useLecture<PageApi<Cours>>(
    annee && peut("exam.create") && !lectureSeule
      ? "/assessment/courses"
      : null,
    { parametres: { ...parametres, can_create: true, page_size: 1 } },
  );
  const liste = useListe<Evaluation>(
    annee ? "/assessment/evaluations" : null,
    {
      filtres: ["class_id", "class_subject_id", "period_id", "status"],
      parametres,
    },
  );
  const nombreCreables = creables.data?.total ?? 0;
  const peutCreer = nombreCreables > 0;
  // Le cours du filtre, sinon le seul où l'on peut créer.
  const coursInitial =
    accessibles.find(
      (c) =>
        c.can_create &&
        c.class_subject_id === liste.valeurs.class_subject_id,
    ) ?? (nombreCreables === 1 ? creables.data?.items[0] : undefined);
  const ajouter = peutCreer ? (
    <Button onClick={() => setCreation(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Créer une évaluation
    </Button>
  ) : null;

  if (!annee) {
    return (
      <CorpsPage>
        <EntetePage titre="Évaluations" />
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Les évaluations se créent dans une année active."
        />
      </CorpsPage>
    );
  }
  return (
    <CorpsPage>
      <EntetePage
        titre="Évaluations"
        precision={annee.name}
        actions={
          <>
            {ajouter}
            <MenuActions
              contour
              libelle="Autres écrans de notes"
              actions={[
                {
                  libelle: "Carnet d'un cours",
                  icone: Table2,
                  href: liste.valeurs.class_subject_id
                    ? `/enseignement/carnet?class_subject_id=${liste.valeurs.class_subject_id}`
                    : "/enseignement/carnet",
                },
                {
                  libelle: "Notes manquantes",
                  icone: CircleAlert,
                  href: "/enseignement/notes-manquantes",
                },
              ]}
            />
          </>
        }
      />
      <TableauListe
        liste={liste}
        legende="Évaluations"
        entite={{ singulier: "évaluation", pluriel: "évaluations" }}
        filtres={[
          ...(filtreCours.options.length > 1 ? [filtreCours] : []),
          ...(estCourante && session.periods.length > 0
            ? [
                {
                  cle: "period_id",
                  libelle: "Période",
                  options: session.periods.map((p) => ({
                    valeur: p.id,
                    libelle: p.name,
                  })),
                },
              ]
            : []),
          {
            cle: "status",
            libelle: "Statut",
            options: [
              { valeur: "open", libelle: "En saisie" },
              { valeur: "published", libelle: "Publiée" },
              { valeur: "hidden", libelle: MASQUEE },
            ],
          },
        ]}
        cle={(e) => e.id}
        href={(e) => `/enseignement/evaluations/${e.id}`}
        colonnes={[
          {
            cle: "title",
            titre: "Évaluation",
            triable: true,
            rendu: (e) => (
              <span className="flex items-center gap-3">
                <PastilleMatiere nom={e.subject.name} />
                <span className="min-w-0 break-words">{e.title}</span>
              </span>
            ),
          },
          {
            cle: "subject",
            titre: "Cours",
            triable: true,
            rendu: (e) => (
              <span className="flex flex-wrap items-baseline gap-x-1.5 md:flex-col">
                <span className="md:text-texte-1">{e.subject.name}</span>
                <span aria-hidden="true" className="md:hidden">
                  ·
                </span>
                <span className="md:text-caption md:text-texte-2">
                  {e.class.display_name}
                </span>
              </span>
            ),
          },
          {
            cle: "date",
            titre: "Date",
            triable: true,
            className: "whitespace-nowrap",
            rendu: (e) => (
              <span className="flex flex-wrap items-baseline gap-x-1.5 tabular md:flex-col">
                <span>{formatDate(e.evaluation_date)}</span>
                <span className="hidden text-caption text-texte-2 md:block">
                  {e.period.name}
                </span>
              </span>
            ),
          },
          {
            cle: "max",
            titre: "Sur",
            triable: true,
            alignement: "droite",
            mobile: "masquee",
            // Avant 1280 px, la place manque ; l'évaluation ouverte le dit.
            className: "hidden xl:table-cell",
            rendu: (e) => formatDecimal(e.max_score),
          },
          {
            cle: "saisies",
            titre: "Notes",
            alignement: "droite",
            mobile: "precision",
            rendu: (e) => <NotesEntrees evaluation={e} />,
          },
          {
            cle: "avancement",
            titre: "État",
            mobile: "valeur",
            className: "md:pl-6",
            rendu: (e) => <EtatEvaluation evaluation={e} />,
          },
        ]}
        vide={
          <EmptyState
            icon={NotebookPen}
            title="Aucune évaluation pour l'instant."
            description={
              peutCreer
                ? "Créez une évaluation pour saisir les notes de vos élèves."
                : cours.isSuccess && accessibles.length === 0
                  ? "Aucun cours ne vous est affecté cette année."
                  : "Elles apparaîtront ici dès leur création."
            }
            action={ajouter ?? undefined}
          />
        }
      />
      <Sheet open={creation} onOpenChange={setCreation}>
        <SheetContent titre="Créer une évaluation">
          <FormulaireEvaluation
            annee={annee.id}
            coursInitial={coursInitial}
            surFin={(evaluation) => {
              setCreation(false);
              router.push(`/enseignement/evaluations/${evaluation.id}`);
            }}
            surAnnulation={() => setCreation(false)}
          />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
