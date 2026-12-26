"use client";

/**
 * Structure pédagogique (UC-ACD-001, UC-ACD-002) : niveaux, cycles et grades
 * en arbre, sections du secondaire à la suite.
 */

import * as React from "react";
import { Pencil, Plus, Sparkles } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { APLATS } from "@/components/patterns/aplats";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { aplatAnnee } from "@/features/academic/couleurs";
import {
  FormulaireCycle,
  FormulaireGrade,
  FormulaireNiveaux,
  FormulaireSection,
} from "@/features/academic/formulaires-structure";
import { SectionReglesClasses } from "@/features/academic/regles-classes";
import {
  compter,
  gradesDe,
  type Cycle,
  type Grade,
  type Niveau,
  type Section,
  type Structure,
} from "@/features/academic/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

type Edition =
  | { type: "niveaux" }
  | { type: "cycle"; niveau: Niveau; cycle?: Cycle }
  | { type: "grade"; niveau: Niveau; cycle: Cycle; grade?: Grade }
  | { type: "section"; section?: Section };

function titreEdition(edition: Edition): string {
  switch (edition.type) {
    case "niveaux":
      return "Niveaux d'enseignement";
    case "cycle":
      return edition.cycle ? "Modifier le cycle" : "Ajouter un cycle";
    case "grade":
      return edition.grade ? "Modifier le grade" : "Ajouter un grade";
    case "section":
      return edition.section ? "Modifier la section" : "Ajouter une section";
  }
}

function sousTitreEdition(edition: Edition): string | undefined {
  if (edition.type === "cycle") return edition.niveau.name;
  if (edition.type === "grade") {
    return `${edition.niveau.name} · ${edition.cycle.name}`;
  }
  return undefined;
}

/** L'édition porte sur l'état courant : une relecture doit s'y voir. */
function actualiser(edition: Edition, structure: Structure): Edition {
  const niveaux = structure.levels;
  if (edition.type === "niveaux") return edition;
  if (edition.type === "section") {
    const id = edition.section?.id;
    return {
      ...edition,
      section: structure.sections.find((section) => section.id === id),
    };
  }
  const niveau =
    niveaux.find(({ id }) => id === edition.niveau.id) ?? edition.niveau;
  const cycleId = edition.cycle?.id;
  if (edition.type === "cycle") {
    return {
      ...edition,
      niveau,
      cycle: niveau.cycles.find(({ id }) => id === cycleId),
    };
  }
  const gradeId = edition.grade?.id;
  return {
    ...edition,
    niveau,
    cycle: niveau.cycles.find(({ id }) => id === cycleId) ?? edition.cycle,
    grade: niveau.cycles
      .flatMap(({ grades }) => grades)
      .find(({ id }) => id === gradeId),
  };
}

function Inactif() {
  return <span className="text-texte-3">Désactivé</span>;
}

function LigneGrade({
  grade,
  sections,
  surModification,
}: {
  grade: Grade;
  sections: readonly Section[];
  surModification: (() => void) | null;
}) {
  const proposees = grade.section_ids
    .map((id) => sections.find((section) => section.id === id)?.name)
    .filter((nom): nom is string => Boolean(nom));
  const details = [
    grade.requires_section
      ? proposees.length > 0
        ? `Section exigée : ${proposees.join(", ")}`
        : null
      : proposees.length > 0
        ? `Sections possibles : ${proposees.join(", ")}`
        : null,
    grade.class_count > 0 ? compter(grade.class_count, "classe") : null,
  ].filter(Boolean);
  const ouvert = grade.active && grade.class_count > 0;
  return (
    <li
      className={cn(
        "relative isolate flex min-h-28 min-w-0 flex-col justify-between gap-3 overflow-hidden rounded-xl p-4",
        // En couleur s'il a des classes cette année, à sa couleur partout.
        ouvert ? APLATS[aplatAnnee(grade.name)] : "bg-structure text-texte-1",
      )}
    >
      {grade.active ? null : (
        <span
          aria-hidden="true"
          className="hachure absolute inset-0 -z-1 text-texte-3 opacity-15"
        />
      )}
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-col">
          <span className="text-headline font-semibold break-words">
            {grade.name}
          </span>
          <span className="text-caption">
            {grade.code}
            {grade.active ? "" : " · Désactivé"}
          </span>
        </div>
        {surModification ? (
          <Button
            variant="ghost"
            size="icone"
            aria-label={`Modifier ${grade.name}`}
            onClick={surModification}
            className={cn(
              "-mt-1.5 -mr-1.5",
              ouvert
                ? "bg-fond text-texte-1 hover:bg-fond"
                : "text-texte-2 hover:text-texte-1",
            )}
          >
            <Pencil aria-hidden="true" strokeWidth={1.75} className="size-4" />
          </Button>
        ) : null}
      </div>
      <div className="flex flex-col gap-0.5 text-caption">
        {details.length > 0 ? <span>{details.join(" · ")}</span> : null}
        {grade.requires_section && proposees.length === 0 ? (
          <span className="font-medium text-alerte">
            Section exigée, aucune proposée
          </span>
        ) : null}
      </div>
    </li>
  );
}

function BlocCycle({
  cycle,
  niveau,
  sections,
  surEdition,
}: {
  cycle: Cycle;
  niveau: Niveau;
  sections: readonly Section[];
  surEdition: ((edition: Edition) => void) | null;
}) {
  const idTitre = React.useId();
  return (
    <li className="flex flex-col">
      <div className="flex min-h-11 items-center gap-3">
        <h3 id={idTitre} className="text-headline font-semibold">
          {cycle.name}
        </h3>
        <span className="text-caption text-texte-3">{cycle.code}</span>
        {cycle.active ? null : <Inactif />}
        {surEdition ? (
          <div className="ml-auto">
            <MenuActions
              libelle={`Actions pour ${cycle.name}`}
              actions={[
                {
                  libelle: "Ajouter un grade",
                  icone: Plus,
                  surChoix: () => surEdition({ type: "grade", niveau, cycle }),
                },
                {
                  libelle: "Modifier le cycle",
                  icone: Pencil,
                  surChoix: () => surEdition({ type: "cycle", niveau, cycle }),
                },
              ]}
            />
          </div>
        ) : null}
      </div>
      {cycle.grades.length === 0 ? (
        <div className="flex flex-wrap items-center gap-x-3 rounded-xl bg-structure px-4 py-2 text-small text-texte-2">
          Aucun grade dans ce cycle.
          {surEdition ? (
            <Button
              variant="ghost"
              onClick={() => surEdition({ type: "grade", niveau, cycle })}
            >
              Ajouter un grade
            </Button>
          ) : null}
        </div>
      ) : (
        <ul
          aria-labelledby={idTitre}
          className="grid gap-3 sm:grid-cols-[repeat(auto-fill,minmax(min(100%,15rem),1fr))]"
        >
          {cycle.grades.map((grade) => (
            <LigneGrade
              key={grade.id}
              grade={grade}
              sections={sections}
              surModification={
                surEdition
                  ? () => surEdition({ type: "grade", niveau, cycle, grade })
                  : null
              }
            />
          ))}
        </ul>
      )}
    </li>
  );
}

function ContenuStructure({
  structure,
  surEdition,
  peutActiver,
}: {
  structure: Structure;
  surEdition: ((edition: Edition) => void) | null;
  peutActiver: boolean;
}) {
  const initialiser = useEcriture<
    { levels: string[] },
    { created: { cycles: number; grades: number } }
  >({
    chemin: "/academics/structure/initialize",
    invalide: ["/academics"],
    succes: ({ created }) =>
      created.cycles + created.grades === 0
        ? "Tous les grades usuels sont déjà présents."
        : `${compter(created.grades, "grade ajouté", "grades ajoutés")}, à adapter à votre école.`,
  });
  const { levels: niveaux, sections } = structure;
  const grades = gradesDe(structure);
  const secondaire = niveaux.some((niveau) => niveau.code === "secondaire");

  if (niveaux.length === 0) {
    return (
      <EmptyState
        title="Aucun niveau d'enseignement n'est activé."
        description={
          peutActiver
            ? "Choisissez les niveaux de votre école pour construire sa structure."
            : "La direction doit d'abord choisir les niveaux de l'école."
        }
        action={
          peutActiver && surEdition ? (
            <Button onClick={() => surEdition({ type: "niveaux" })}>
              Choisir les niveaux
            </Button>
          ) : undefined
        }
      />
    );
  }

  return (
    <>
      {initialiser.error ? (
        <AlerteErreur
          titre={initialiser.error.message}
          details={initialiser.error.details}
          requestId={initialiser.error.requestId}
        />
      ) : null}
      {niveaux.map((niveau) => (
        <SectionPage
          key={niveau.id}
          titre={niveau.name}
          actions={
            surEdition && niveau.cycles.length > 0 ? (
              <>
                <Button
                  variant="ghost"
                  onClick={() => surEdition({ type: "cycle", niveau })}
                >
                  <Plus aria-hidden="true" className="size-4" />
                  Ajouter un cycle
                </Button>
                <MenuActions
                  libelle={`Autres actions pour ${niveau.name}`}
                  actions={[
                    {
                      libelle: "Compléter avec les grades usuels",
                      icone: Sparkles,
                      desactivee: initialiser.isPending,
                      surChoix: () =>
                        initialiser.mutate({ levels: [niveau.code] }),
                    },
                  ]}
                />
              </>
            ) : null
          }
        >
          {niveau.cycles.length === 0 ? (
            <div className="flex flex-col gap-3 py-2">
              <p className="max-w-texte text-small text-texte-2">
                Aucun cycle dans ce niveau. Vous pouvez partir de la structure
                usuelle en RDC, puis renommer, désactiver ou compléter ses
                grades.
              </p>
              {surEdition ? (
                <div className="flex flex-wrap gap-2">
                  <Button
                    variant="secondary"
                    loading={
                      initialiser.isPending &&
                      initialiser.variables?.levels.includes(niveau.code)
                    }
                    loadingText="Création…"
                    onClick={() => initialiser.mutate({ levels: [niveau.code] })}
                  >
                    Partir de la structure usuelle
                  </Button>
                  <Button
                    variant="ghost"
                    onClick={() => surEdition({ type: "cycle", niveau })}
                  >
                    Ajouter un cycle
                  </Button>
                </div>
              ) : null}
            </div>
          ) : (
            <ul className="flex flex-col gap-6">
              {niveau.cycles.map((cycle) => (
                <BlocCycle
                  key={cycle.id}
                  cycle={cycle}
                  niveau={niveau}
                  sections={sections}
                  surEdition={surEdition}
                />
              ))}
            </ul>
          )}
        </SectionPage>
      ))}

      {secondaire ? (
        <SectionPage
          titre="Sections du secondaire"
          aide="Une section distingue les filières d'un même grade."
        >
          {sections.length === 0 ? (
            <p className="py-2 text-small text-texte-2">
              Aucune section. Ajoutez celles que votre école propose.
            </p>
          ) : (
            <Tableau
              legende="Sections du secondaire"
              lignes={sections}
              cle={(section) => section.id}
              actions={
                surEdition
                  ? (section) => (
                      <Button
                        variant="ghost"
                        size="icone"
                        aria-label={`Modifier la section ${section.name}`}
                        onClick={() => surEdition({ type: "section", section })}
                        className="text-texte-2 hover:text-texte-1"
                      >
                        <Pencil
                          aria-hidden="true"
                          strokeWidth={1.75}
                          className="size-4"
                        />
                      </Button>
                    )
                  : undefined
              }
              colonnes={[
                {
                  cle: "name",
                  titre: "Section",
                  rendu: (section) => (
                    <span className="font-semibold">{section.name}</span>
                  ),
                },
                {
                  cle: "code",
                  titre: "Code",
                  rendu: (section) => (
                    <span className="font-mono text-caption">
                      {section.code}
                    </span>
                  ),
                },
                {
                  cle: "grades",
                  titre: "Proposée en",
                  rendu: (section) =>
                    section.grade_ids.length === 0 ? (
                      <span className="text-alerte">Aucun grade</span>
                    ) : (
                      grades
                        .filter((grade) => section.grade_ids.includes(grade.id))
                        .map((grade) => grade.name)
                        .join(", ")
                    ),
                },
                {
                  cle: "classes",
                  titre: "Classes",
                  alignement: "droite",
                  mobile: "masquee",
                  rendu: (section) => section.class_count,
                },
                {
                  cle: "active",
                  titre: "Statut",
                  mobile: "valeur",
                  rendu: (section) =>
                    section.active ? (
                      <span className="text-texte-2">Active</span>
                    ) : (
                      <span className="text-texte-3">Désactivée</span>
                    ),
                },
              ]}
            />
          )}
        </SectionPage>
      ) : null}

      {surEdition ? <SectionReglesClasses structure={structure} /> : null}
    </>
  );
}

export function EcranStructure() {
  const { peut } = usePermissions();
  const lecture = useLecture<Structure>("/academics/structure");
  const structure = lecture.data;
  const [ouverte, setEdition] = React.useState<Edition | null>(null);
  const edition = ouverte && structure ? actualiser(ouverte, structure) : null;
  const modifiable = peut("academic.structure.manage");
  const peutActiver = peut("tenant.settings.update");
  const secondaire = structure?.levels.some((n) => n.code === "secondaire");
  const fermer = () => setEdition(null);

  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Structure pédagogique"
        contexte={
          structure
            ? [
                compter(structure.levels.length, "niveau", "niveaux"),
                compter(gradesDe(structure).length, "grade"),
                secondaire ? compter(structure.sections.length, "section") : null,
              ]
            : undefined
        }
        actions={
          modifiable && structure && structure.levels.length > 0 ? (
            <div className="flex flex-wrap gap-2 max-md:w-min">
              {peutActiver ? (
                <Button
                  variant="secondary"
                  onClick={() => setEdition({ type: "niveaux" })}
                >
                  Niveaux d&apos;enseignement
                </Button>
              ) : null}
              {secondaire ? (
                <Button onClick={() => setEdition({ type: "section" })}>
                  <Plus aria-hidden="true" className="size-4.5" />
                  Ajouter une section
                </Button>
              ) : null}
            </div>
          ) : null
        }
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="La structure n'a pas pu être chargée."
      >
        {(donnees) => (
          <ContenuStructure
            structure={donnees}
            surEdition={modifiable ? setEdition : null}
            peutActiver={peutActiver}
          />
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {edition && structure ? (
          <SheetContent
            titre={titreEdition(edition)}
            description={sousTitreEdition(edition)}
          >
            {edition.type === "niveaux" ? (
              <FormulaireNiveaux surFin={fermer} />
            ) : edition.type === "cycle" ? (
              <FormulaireCycle
                key={edition.cycle?.version}
                niveau={edition.niveau}
                cycle={edition.cycle}
                surFin={fermer}
              />
            ) : edition.type === "grade" ? (
              <FormulaireGrade
                key={edition.grade?.version}
                niveau={edition.niveau}
                cycle={edition.cycle}
                grade={edition.grade}
                sections={structure.sections}
                surFin={fermer}
              />
            ) : (
              <FormulaireSection
                key={edition.section?.version}
                structure={structure}
                section={edition.section}
                surFin={fermer}
              />
            )}
          </SheetContent>
        ) : null}
      </Sheet>
    </CorpsPage>
  );
}
