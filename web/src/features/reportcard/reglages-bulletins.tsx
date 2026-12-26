"use client";

/**
 * Réglages propres à l'école du modèle RDC-REF-V1 (US-12-01). Les colonnes, la
 * formule, l'arrondi et le classement appartiennent au format et ne se règlent
 * pas ici.
 */

import * as React from "react";
import Link from "next/link";
import { useFieldArray, useFormContext } from "react-hook-form";
import { Plus, Trash2 } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { REGLES_ANNUELLES } from "./format";
import type { Modele } from "./types";

const echelle = z
  .array(
    z.object({
      code: texteRequis("Indiquez un code.", 5),
      label: texteRequis("Indiquez un libellé.", 40),
    }),
  )
  .max(10, "Dix échelons au maximum.")
  .superRefine((echelons, contexte) => {
    const vus = new Set<string>();
    echelons.forEach(({ code }, index) => {
      const cle = code.trim().toLowerCase();
      if (cle && vus.has(cle)) {
        contexte.addIssue({
          code: "custom",
          path: [index, "code"],
          message: "Ce code est déjà utilisé.",
        });
      }
      vus.add(cle);
    });
  });

const schema = z.object({
  annual_aggregation: z.enum([
    "annual_weighted_percentage",
    "average_semester_percentages",
  ]),
  settings: z.object({
    ministry: texteRequis("Indiquez le ministère à imprimer.", 150),
    head_title: texteRequis("Indiquez la fonction du signataire.", 60),
    head_name: texteOptionnel(100),
    footer_note: texteOptionnel(200),
    show_rank: z.boolean(),
    show_interim_decision: z.boolean(),
    parent_signature: z.boolean(),
    ungraded_subjects: z.enum(["exclude", "block"]),
    annual_landscape: z.boolean(),
    verification_code: z.boolean(),
    student_photo: z.boolean(),
    conduct_scale: echelle,
    application_scale: echelle,
  }),
});

function Echelle({
  nom,
  titre,
}: {
  nom: "settings.conduct_scale" | "settings.application_scale";
  titre: string;
}) {
  const { control } = useFormContext();
  const { fields, append, remove } = useFieldArray({ control, name: nom });
  return (
    <fieldset className="flex flex-col gap-3">
      <legend className="pb-1 text-small font-medium">{titre}</legend>
      {fields.length === 0 ? (
        <p className="text-small text-texte-2">
          Aucune échelle : la valeur se saisit librement.
        </p>
      ) : null}
      {fields.map((champ, index) => (
        <div key={champ.id} className="flex items-start gap-3">
          <ChampTexte
            nom={`${nom}.${index}.code`}
            libelle={`Code ${index + 1}`}
            maxLength={5}
            className="w-24 shrink-0"
          />
          <ChampTexte
            nom={`${nom}.${index}.label`}
            libelle={`Libellé ${index + 1}`}
            maxLength={40}
            className="min-w-0 flex-1"
          />
          <Button
            type="button"
            variant="ghost"
            size="icone"
            aria-label={`Retirer l'échelon ${index + 1} de « ${titre} »`}
            className="mt-6"
            onClick={() => remove(index)}
          >
            <Trash2 aria-hidden="true" className="size-4.5" />
          </Button>
        </div>
      ))}
      <Button
        type="button"
        variant="secondary"
        className="self-start"
        disabled={fields.length >= 10}
        onClick={() => append({ code: "", label: "" })}
      >
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un échelon
      </Button>
    </fieldset>
  );
}

function FormulaireModele({ modele }: { modele: Modele }) {
  const { settings: reglages } = modele;
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      annual_aggregation: modele.annual_aggregation,
      settings: {
        ...reglages,
        head_name: reglages.head_name ?? "",
        footer_note: reglages.footer_note ?? "",
      },
    },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, Modele>({
    methode: "PUT",
    chemin: "/report-cards/template",
    corps: (saisie) => ({ ...saisie, version: modele.version }),
    invalide: ["/report-cards"],
    succes: (suivant) =>
      suivant.template_version > modele.template_version
        ? `Version ${suivant.template_version} du modèle créée.`
        : "Modèle enregistré.",
  });
  // `watch` retient la règle choisie pour l'expliquer sous le champ.
  const regle = formulaire.watch("annual_aggregation");
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <SectionPage titre="En-tête et signatures">
        <ChampTexte
          nom="settings.ministry"
          libelle="Ministère imprimé en tête"
          maxLength={150}
        />
        <RangeeChamps>
          <ChampTexte
            nom="settings.head_title"
            libelle="Fonction du signataire"
            aide="Par exemple : Le Préfet des études."
            maxLength={60}
          />
          <ChampTexte
            nom="settings.head_name"
            libelle="Nom du signataire"
            aide="Si l'école a enregistré sa signature, le nom et la fonction qui l'accompagnent remplacent ceux-ci."
            facultatif
            maxLength={100}
          />
        </RangeeChamps>
        <ChampInterrupteur
          nom="settings.parent_signature"
          libelle="Prévoir la signature du parent"
        />
        <ChampTexte
          nom="settings.footer_note"
          libelle="Mention en bas du bulletin"
          facultatif
          maxLength={200}
        />
      </SectionPage>

      <SectionPage titre="Rang, décision et année">
        <ChampInterrupteur
          nom="settings.show_rank"
          libelle="Afficher la place de l'élève"
        />
        <ChampInterrupteur
          nom="settings.show_interim_decision"
          libelle="Afficher la décision avant la fin de l'année"
          aide="Elle figure toujours sur le bulletin annuel."
        />
        <ChampChoix
          nom="annual_aggregation"
          libelle="Calcul du résultat annuel"
          aide={REGLES_ANNUELLES[regle].aide}
          options={Object.entries(REGLES_ANNUELLES).map(
            ([valeur, { libelle }]) => ({ valeur, libelle }),
          )}
        />
        <ChampChoix
          nom="settings.ungraded_subjects"
          libelle="Cours obligatoire sans aucune note"
          aide="Un cours optionnel sans note est toujours imprimé avec un tiret."
          options={[
            {
              valeur: "exclude",
              libelle: "Imprimer un tiret et l'exclure des totaux",
            },
            { valeur: "block", libelle: "Refuser la publication du bulletin" },
          ]}
        />
        <p className="text-small text-texte-2">
          Les seuils et les libellés de décision se règlent dans{" "}
          <Link
            href="/configuration/notation"
            className="font-medium text-action hover:underline"
          >
            Notation
          </Link>
          .
        </p>
      </SectionPage>

      <SectionPage titre="Impression">
        <ChampInterrupteur
          nom="settings.annual_landscape"
          libelle="Synthèse annuelle en paysage"
          aide="Une ligne par cours, les parties de l'année côte à côte. Trop nombreuses pour la page, elles restent en portrait, comme les autres bulletins."
        />
        <ChampInterrupteur
          nom="settings.student_photo"
          libelle="Photo de l'élève"
          aide="Près de son identité, s'il en a une. Une photo retirée de sa fiche disparaît aussi des réimpressions."
        />
        <ChampInterrupteur
          nom="settings.verification_code"
          libelle="Code QR de vérification"
          aide="Imprimé sur chaque bulletin publié. Il mène à une page qui dit si le document est authentique, sans nommer l'élève."
        />
      </SectionPage>

      <SectionPage titre="Conduite et application">
        <Echelle nom="settings.conduct_scale" titre="Échelle de conduite" />
        <Echelle
          nom="settings.application_scale"
          titre="Échelle d'application"
        />
      </SectionPage>
      <ActionsFormulaire libelle="Enregistrer le modèle" />
    </Formulaire>
  );
}

export function ReglagesBulletins() {
  const lecture = useLecture<Modele>("/report-cards/template");
  const modele = lecture.data;
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre="Modèle de bulletin"
        contexte={
          modele
            ? [modele.format_code, `version ${modele.template_version}`]
            : undefined
        }
      />
      {modele?.used_at ? (
        <Alerte
          titre={`Des bulletins publiés utilisent la version ${modele.template_version}.`}
        >
          Ils ne changeront pas : enregistrer crée la version{" "}
          {modele.template_version + 1}, appliquée aux prochains bulletins.
        </Alerte>
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Le modèle n'a pas pu être chargé."
      >
        {(donnees) => (
          <FormulaireModele
            key={`${donnees.id}-${donnees.version}`}
            modele={donnees}
          />
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
