"use client";

import * as React from "react";
import { useFormContext, useWatch } from "react-hook-form";
import {
  ChampCase,
  ChampChoix,
  ChampRecherche,
  ChampTexte,
  RangeeChamps,
} from "@/components/formulaire";
import {
  LIBELLES_RELATION,
  enOptions,
  formatTelephone,
} from "@/features/eleves/libelles";
import type { Tuteur } from "@/features/eleves/types";
import { usePermissions } from "@/lib/session";

/** « +243 81 234 56 78 · parent de Kabila Aline, Kabila Jean ». */
export function resumeTuteur(tuteur: Tuteur): string {
  const enfants = tuteur.children.map((enfant) => enfant.student.display_name);
  return [
    tuteur.phone ? formatTelephone(tuteur.phone) : null,
    enfants.length > 0 ? `suit ${enfants.join(", ")}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

/**
 * Saisie d'un tuteur : une fiche existante, retrouvée par la recherche, ou
 * l'identité d'une nouvelle personne. `prefixe` situe le tuteur dans une liste
 * (`guardians.0.`).
 */
export function ChampsTuteur({
  prefixe = "",
  existant = null,
}: {
  prefixe?: string;
  existant?: Tuteur | null;
}) {
  const { peut } = usePermissions();
  const { control } = useFormContext();
  const choisi = useWatch({ control, name: `${prefixe}guardian_id` }) as string;
  const [fiche, setFiche] = React.useState<Tuteur | null>(existant);

  return (
    <div className="flex flex-col gap-4">
      {peut("parent.read") ? (
        <ChampRecherche<Tuteur>
          nom={`${prefixe}guardian_id`}
          libelle="Tuteur déjà enregistré"
          aide="Frère ou sœur dans l'école : retrouvez la fiche par nom ou téléphone."
          facultatif
          chemin="/guardians"
          cleDe={(tuteur) => tuteur.id}
          libelleDe={(tuteur) => tuteur.person.display_name}
          detailDe={resumeTuteur}
          invite="Nom ou téléphone"
          aucun="Aucun tuteur trouvé. Remplissez une nouvelle fiche ci-dessous."
          initial={existant}
          surChoix={setFiche}
        />
      ) : null}
      {choisi ? (
        fiche ? (
          <p className="text-small text-texte-2">{resumeTuteur(fiche)}</p>
        ) : null
      ) : (
        <>
          <RangeeChamps>
            <ChampTexte nom={`${prefixe}last_name`} libelle="Nom" />
            <ChampTexte
              nom={`${prefixe}middle_name`}
              libelle="Post-nom"
              facultatif
            />
          </RangeeChamps>
          <RangeeChamps>
            <ChampTexte nom={`${prefixe}first_name`} libelle="Prénom" />
            <ChampTexte
              nom={`${prefixe}phone`}
              libelle="Téléphone"
              type="tel"
              inputMode="tel"
              facultatif
            />
          </RangeeChamps>
          <RangeeChamps>
            <ChampTexte
              nom={`${prefixe}email`}
              libelle="E-mail"
              type="email"
              inputMode="email"
              facultatif
            />
            <ChampTexte
              nom={`${prefixe}occupation`}
              libelle="Profession"
              facultatif
            />
          </RangeeChamps>
        </>
      )}
      <ChampChoix
        nom={`${prefixe}relationship_type`}
        libelle="Lien avec l'élève"
        options={enOptions(LIBELLES_RELATION)}
      />
      <ChampCase nom={`${prefixe}is_legal`} libelle="Responsable légal" />
    </div>
  );
}
