"use client";

/** Formulaires en feuille latérale : niveaux, cycles, grades et sections. */

import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { AnneesCloturees } from "@/features/academic/annees-cloturees";
import { ChampCases } from "@/features/academic/champ-cases";
import { codeRequis, entierOptionnel } from "@/features/academic/schemas";
import {
  NOMS_NIVEAUX,
  compter,
  gradesDe,
  type CodeNiveau,
  type Cycle,
  type Grade,
  type Niveau,
  type Section,
  type Structure,
} from "@/features/academic/types";
import { VersionPerimee } from "@/features/academic/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";

const RELIRE = ["/academics"];
const rangOptionnel = () =>
  entierOptionnel("Indiquez un rang de 1 à 999.", 1, 999);

type SurFin = { surFin: () => void };

function ChampsCodeNom({ exemple }: { exemple: { code: string; nom: string } }) {
  return (
    <>
      <ChampTexte
        nom="name"
        libelle="Nom"
        maxLength={100}
        aide={`Affiché partout, par exemple « ${exemple.nom} ».`}
      />
      <RangeeChamps>
        <ChampTexte
          nom="code"
          libelle="Code"
          maxLength={20}
          aide={`Court et unique, par exemple ${exemple.code}.`}
        />
        <ChampTexte
          nom="sequence"
          libelle="Rang d'affichage"
          inputMode="numeric"
          facultatif
          aide="Vide : à la suite des autres."
        />
      </RangeeChamps>
    </>
  );
}

const ACTIF_AIDE =
  "Désactivé, il n'est plus proposé aux nouvelles classes ; les classes existantes le gardent.";

const schemaNiveaux = z.object({
  levels: z.array(z.string()).min(1, "Gardez au moins un niveau."),
});

type NiveauxEcole = { levels: string[]; version: number };

/** Niveaux d'enseignement de l'établissement (`/tenant/education-levels`). */
export function FormulaireNiveaux({ surFin }: SurFin) {
  const lecture = useLecture<NiveauxEcole>("/tenant/education-levels");
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les niveaux n'ont pas pu être chargés."
      chargement={<SkeletonTable rows={3} columns={1} />}
    >
      {(niveaux) => (
        <SaisieNiveaux
          key={niveaux.version}
          niveaux={niveaux}
          surFin={surFin}
        />
      )}
    </EtatLecture>
  );
}

function SaisieNiveaux({ niveaux, surFin }: SurFin & { niveaux: NiveauxEcole }) {
  const formulaire = useFormulaire({
    schema: schemaNiveaux,
    valeurs: { levels: niveaux.levels },
  });
  const enregistrer = useEcriture<{ levels: string[] }>({
    methode: "PUT",
    chemin: "/tenant/education-levels",
    corps: ({ levels }) => ({ levels, version: niveaux.version }),
    invalide: ["/academics", "/tenant"],
    succes: "Niveaux d'enseignement enregistrés.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee
        erreur={enregistrer.error}
        chemin="/tenant/education-levels"
      />
      <ChampCases
        nom="levels"
        libelle="Niveaux proposés par l'école"
        aide="Un niveau qui a déjà des cycles ou des sections ne peut pas être retiré."
        aucun=""
        options={(Object.keys(NOMS_NIVEAUX) as CodeNiveau[]).map((code) => ({
          valeur: code,
          libelle: NOMS_NIVEAUX[code],
        }))}
      />
      <ActionsFormulaire
        libelle="Enregistrer les niveaux"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

const schemaCycle = z.object({
  name: texteRequis("Indiquez le nom du cycle.", 100),
  code: codeRequis(),
  sequence: rangOptionnel(),
  active: z.boolean(),
});

export function FormulaireCycle({
  niveau,
  cycle,
  surFin,
}: SurFin & { niveau: Niveau; cycle?: Cycle }) {
  const formulaire = useFormulaire({
    schema: schemaCycle,
    valeurs: {
      name: cycle?.name ?? "",
      code: cycle?.code ?? "",
      sequence: cycle ? String(cycle.sequence) : "",
      active: cycle?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaCycle>>({
    methode: cycle ? "PUT" : "POST",
    chemin: cycle ? `/academics/cycles/${cycle.id}` : "/academics/cycles",
    corps: (saisie) => ({
      ...saisie,
      education_level_id: niveau.id,
      version: cycle?.version,
    }),
    invalide: RELIRE,
    succes: "Cycle enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampsCodeNom exemple={{ code: "MOY", nom: "Degré moyen" }} />
      <AnneesCloturees annees={cycle?.closed_years} champs={["name", "code"]} />
      {cycle ? (
        <ChampInterrupteur nom="active" libelle="Cycle actif" aide={ACTIF_AIDE} />
      ) : null}
      <ActionsFormulaire libelle="Enregistrer le cycle" surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaGrade = z.object({
  cycle_id: z.string(),
  name: texteRequis("Indiquez le nom du grade.", 100),
  code: codeRequis(),
  sequence: rangOptionnel(),
  requires_section: z.boolean(),
  section_ids: z.array(z.string()),
  active: z.boolean(),
});

export function FormulaireGrade({
  niveau,
  cycle,
  grade,
  sections,
  surFin,
}: SurFin & {
  niveau: Niveau;
  cycle: Cycle;
  grade?: Grade;
  sections: readonly Section[];
}) {
  const secondaire = niveau.code === "secondaire";
  // Un cycle désactivé ne reçoit plus de grade, mais garde ceux qu'il a.
  const cycles = niveau.cycles.filter(
    ({ active, id }) => active || id === cycle.id,
  );
  const formulaire = useFormulaire({
    schema: schemaGrade,
    valeurs: {
      cycle_id: cycle.id,
      name: grade?.name ?? "",
      code: grade?.code ?? "",
      sequence: grade ? String(grade.sequence) : "",
      requires_section: grade?.requires_section ?? false,
      section_ids: grade?.section_ids ?? [],
      active: grade?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaGrade>>({
    methode: grade ? "PUT" : "POST",
    chemin: grade ? `/academics/grades/${grade.id}` : "/academics/grades",
    corps: (saisie) => ({ ...saisie, version: grade?.version }),
    invalide: RELIRE,
    succes: "Grade enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampsCodeNom exemple={{ code: "3P", nom: "3e primaire" }} />
      {grade && cycles.length > 1 ? (
        <ChampChoix
          nom="cycle_id"
          libelle="Cycle"
          aide="Le changer déplace aussi ses classes. Vérifiez alors le rang d'affichage."
          options={cycles.map(({ id, name }) => ({ valeur: id, libelle: name }))}
        />
      ) : null}
      <AnneesCloturees
        annees={grade?.closed_years}
        champs={["name", "code", "cycle_id"]}
      />
      {secondaire ? (
        <>
          <ChampInterrupteur
            nom="requires_section"
            libelle="Section exigée"
            aide="Chaque classe de ce grade doit alors porter une section."
          />
          <ChampCases
            nom="section_ids"
            libelle="Sections proposées"
            aucun="Aucune section n'est encore créée."
            options={sections
              .filter(
                (section) =>
                  section.active || grade?.section_ids.includes(section.id),
              )
              .map((section) => ({
                valeur: section.id,
                libelle: section.name,
                detail: section.active ? undefined : "désactivée",
              }))}
          />
        </>
      ) : null}
      {grade ? (
        <ChampInterrupteur nom="active" libelle="Grade actif" aide={ACTIF_AIDE} />
      ) : null}
      <ActionsFormulaire libelle="Enregistrer le grade" surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaSection = z.object({
  name: texteRequis("Indiquez le nom de la section.", 100),
  code: codeRequis(),
  sequence: rangOptionnel(),
  grade_ids: z.array(z.string()),
  active: z.boolean(),
});

export function FormulaireSection({
  structure,
  section,
  surFin,
}: SurFin & { structure: Structure; section?: Section }) {
  const grades = gradesDe(structure).filter(
    (grade) => grade.niveau === "secondaire",
  );
  const formulaire = useFormulaire({
    schema: schemaSection,
    valeurs: {
      name: section?.name ?? "",
      code: section?.code ?? "",
      sequence: section ? String(section.sequence) : "",
      // Une nouvelle section vaut en général pour tous les grades concernés.
      grade_ids:
        section?.grade_ids ??
        grades
          .filter((grade) => grade.requires_section && grade.ouvert)
          .map((grade) => grade.id),
      active: section?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaSection>>({
    methode: section ? "PUT" : "POST",
    chemin: section
      ? `/academics/sections/${section.id}`
      : "/academics/sections",
    corps: (saisie) => ({ ...saisie, version: section?.version }),
    invalide: RELIRE,
    succes: "Section enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampsCodeNom exemple={{ code: "ELEC", nom: "Électronique" }} />
      <AnneesCloturees
        annees={section?.closed_years}
        champs={["name", "code"]}
      />
      <ChampCases
        nom="grade_ids"
        libelle="Grades qui proposent cette section"
        aucun="Ajoutez d'abord les grades du secondaire."
        options={grades.map((grade) => ({
          valeur: grade.id,
          libelle: grade.name,
          detail: grade.ouvert ? undefined : "désactivé",
        }))}
      />
      {section ? (
        <ChampInterrupteur
          nom="active"
          libelle="Section active"
          aide={
            section.class_count > 0
              ? `${compter(section.class_count, "classe")} la garderont. Désactivée, elle n'est plus proposée aux nouvelles classes.`
              : "Désactivée, elle n'est plus proposée aux nouvelles classes."
          }
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la section"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
