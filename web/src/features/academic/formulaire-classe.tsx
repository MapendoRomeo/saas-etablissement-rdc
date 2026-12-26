"use client";

/** Création et modification d'une classe (UC-ACD-003). */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixOptionnel,
  choixRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ActionsSerie } from "@/features/academic/actions-serie";
import { composerNom, type ReglesClasses } from "@/features/academic/nom-classe";
import { entierOptionnel } from "@/features/academic/schemas";
import {
  NOMS_NIVEAUX,
  STATUTS_CLASSE,
  gradesDe,
  type Classe,
  type Liste,
  type Structure,
} from "@/features/academic/types";
import { VersionPerimee } from "@/features/academic/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

type Campus = { id: string; name: string; active: boolean };

const schemaClasse = z.object({
  grade_id: choixRequis("Choisissez le grade."),
  section_id: choixOptionnel(),
  parallel_code: texteRequis("Indiquez le parallèle (A, B, Bis…).", 20),
  display_name: texteOptionnel(100),
  campus_id: choixOptionnel(),
  capacity: entierOptionnel("La capacité va de 1 à 500 places.", 1, 500),
  status: z.string(),
});
type ValeursClasse = z.input<typeof schemaClasse>;
type SaisieClasse = z.output<typeof schemaClasse>;

function valeursDe(classe?: Classe): ValeursClasse {
  return {
    grade_id: classe?.grade.id ?? "",
    section_id: classe?.section?.id ?? "",
    parallel_code: classe?.parallel_code ?? "",
    // Composé par le modèle, il suit la section et le parallèle : le champ reste vide.
    display_name: classe?.custom_name ? classe.display_name : "",
    campus_id: classe?.campus?.id ?? "",
    capacity: classe?.capacity ? String(classe.capacity) : "",
    status: classe?.status ?? "active",
  };
}

export type FormulaireClasseProps = {
  /** Année de la classe à créer. */
  anneeId: string;
  classe?: Classe;
  surFin: (classe: Classe) => void;
  surAnnulation: () => void;
};

export function FormulaireClasse(props: FormulaireClasseProps) {
  const lecture = useLecture<Structure>("/academics/structure");
  const { peut } = usePermissions();
  const campus = useLecture<Liste<Campus>>(
    peut("tenant.settings.read") ? "/school/campuses" : null,
  );
  const regles = useLecture<ReglesClasses>("/academics/class-settings");
  // Chaque création de la série repart d'un formulaire neuf, prérempli.
  const [serie, setSerie] = React.useState({
    rang: 0,
    valeurs: valeursDe(props.classe),
  });
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les grades n'ont pas pu être chargés."
    >
      {(structure) => (
        <Champs
          {...props}
          key={serie.rang}
          structure={structure}
          campus={campus.data?.items ?? []}
          regles={regles.data}
          valeurs={serie.valeurs}
          suivante={serie.rang > 0}
          surSuite={(valeurs) =>
            setSerie(({ rang }) => ({
              rang: rang + 1,
              valeurs: { ...valeurs, parallel_code: "", display_name: "" },
            }))
          }
        />
      )}
    </EtatLecture>
  );
}

function Champs({
  anneeId,
  classe,
  structure,
  campus,
  regles,
  valeurs,
  suivante,
  surFin,
  surSuite,
  surAnnulation,
}: FormulaireClasseProps & {
  structure: Structure;
  campus: readonly Campus[];
  regles: ReglesClasses | undefined;
  valeurs: ValeursClasse;
  suivante: boolean;
  surSuite: (valeurs: ValeursClasse) => void;
}) {
  const formulaire = useFormulaire({ schema: schemaClasse, valeurs });
  const suite = React.useRef(false);
  const enregistrer = useEcriture<SaisieClasse, Classe>({
    methode: classe ? "PUT" : "POST",
    chemin: classe ? `/academics/classes/${classe.id}` : "/academics/classes",
    corps: (saisie) => ({
      ...saisie,
      academic_year_id: anneeId,
      version: classe?.version,
    }),
    invalide: ["/academics"],
    succes: ({ display_name, course_count }) =>
      classe
        ? `Classe ${display_name} enregistrée.`
        : course_count > 0
          ? `Classe ${display_name} créée avec ses ${course_count} cours.`
          : `Classe ${display_name} créée.`,
    apresSucces: (enregistree) =>
      suite.current
        ? surSuite(formulaire.getValues())
        : surFin(enregistree),
  });
  const { setFocus } = formulaire;
  React.useEffect(() => {
    if (suivante) setFocus("parallel_code");
  }, [suivante, setFocus]);

  const [gradeId, sectionId, parallele] = useWatch({
    control: formulaire.control,
    name: ["grade_id", "section_id", "parallel_code"],
  });
  const grades = gradesDe(structure).filter(
    (grade) => grade.ouvert || grade.id === classe?.grade.id,
  );
  const grade = grades.find((candidat) => candidat.id === gradeId);
  const sections = structure.sections.filter(
    (section) =>
      grade?.section_ids.includes(section.id) &&
      (section.active || section.id === classe?.section?.id),
  );
  const lieux = campus.filter(
    (lieu) => lieu.active || lieu.id === classe?.campus?.id,
  );
  const section = sections.find(({ id }) => id === sectionId) ?? null;
  // Tant que rien de ce qui le compose ne change, un nom automatique reste le sien.
  const nomGarde =
    classe &&
    !classe.custom_name &&
    gradeId === classe.grade.id &&
    (section?.id ?? null) === (classe.section?.id ?? null) &&
    parallele.trim() === classe.parallel_code;
  const nomCompose = nomGarde
    ? classe.display_name
    : regles && grade && parallele.trim()
      ? composerNom(regles, {
          annee: grade,
          section,
          parallele: parallele.trim(),
        })
      : null;
  const fige = (classe?.student_count ?? 0) > 0;

  async function envoyer(saisie: SaisieClasse) {
    // Une section choisie pour un autre grade ne suit pas le changement.
    if (grade?.requires_section && !section) {
      formulaire.setError("section_id", {
        message: `Choisissez une section : ${grade.name} l'exige.`,
      });
      return;
    }
    await enregistrer.mutateAsync({
      ...saisie,
      section_id: section?.id ?? null,
    });
  }

  return (
    <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampChoix
        nom="grade_id"
        libelle="Grade"
        desactive={fige}
        aide={
          fige
            ? "Le grade et la section ne changent plus : la classe a des élèves."
            : undefined
        }
        options={grades.map((candidat) => ({
          valeur: candidat.id,
          libelle: `${candidat.name} · ${NOMS_NIVEAUX[candidat.niveau]}`,
        }))}
      />
      {sections.length > 0 || grade?.requires_section ? (
        <ChampChoix
          nom="section_id"
          libelle="Section"
          desactive={fige || sections.length === 0}
          facultatif={!grade?.requires_section}
          optionVide={grade?.requires_section ? undefined : "Sans section"}
          aide={
            sections.length === 0
              ? "Ce grade exige une section, mais n'en propose aucune : ajoutez-la dans la structure."
              : undefined
          }
          options={sections.map((section) => ({
            valeur: section.id,
            libelle: section.name,
          }))}
        />
      ) : null}
      <RangeeChamps>
        <ChampTexte
          nom="parallel_code"
          libelle="Parallèle"
          maxLength={20}
          aide="A, B, C, Bis… au choix de l'école."
        />
        <ChampTexte
          nom="capacity"
          libelle="Capacité"
          inputMode="numeric"
          facultatif
          aide="Nombre de places."
        />
      </RangeeChamps>
      <ChampTexte
        nom="display_name"
        libelle="Nom affiché"
        maxLength={100}
        facultatif
        aide={
          nomCompose
            ? `Vide : « ${nomCompose} », selon le modèle de l'école.`
            : "Vide : composé selon le modèle de l'école."
        }
      />
      {/* Une école sur un seul site n'a rien à choisir. */}
      {lieux.length > 1 ? (
        <ChampChoix
          nom="campus_id"
          libelle="Campus"
          facultatif={!classe?.campus}
          optionVide={classe?.campus ? undefined : "Campus principal"}
          options={lieux.map((lieu) => ({
            valeur: lieu.id,
            libelle: lieu.name,
          }))}
        />
      ) : null}
      {classe ? (
        <>
          <ChampSegmente
            nom="status"
            libelle="Statut"
            aide="Verrouillée : ses cours ne changent plus."
            segments={(["planned", "active", "locked"] as const).map(
              (statut) => ({
                valeur: statut,
                libelle: STATUTS_CLASSE[statut],
              }),
            )}
          />
          <ActionsFormulaire
            libelle="Enregistrer la classe"
            surAnnulation={surAnnulation}
          />
        </>
      ) : (
        <ActionsSerie
          libelle="Créer la classe"
          libelleSuite="Créer et continuer"
          surChoix={(continuer) => {
            suite.current = continuer;
          }}
          surAnnulation={surAnnulation}
        />
      )}
    </Formulaire>
  );
}
