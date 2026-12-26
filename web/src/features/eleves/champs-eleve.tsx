"use client";

import * as React from "react";
import { ChevronRight } from "lucide-react";
import { useFormContext } from "react-hook-form";
import {
  ChampChoix,
  ChampDate,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  RangeeChamps,
} from "@/components/formulaire";
import { useCategories } from "@/features/eleves/donnees";
import { LIBELLES_GENRE, enOptions } from "@/features/eleves/libelles";
import { aujourdhui } from "@/lib/format";

/** Identité indispensable de l'élève. */
export function ChampsIdentiteEleve() {
  return (
    <>
      <RangeeChamps>
        <ChampTexte nom="last_name" libelle="Nom" />
        <ChampTexte nom="middle_name" libelle="Post-nom" facultatif />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte nom="first_name" libelle="Prénom" />
        <ChampSegmente
          nom="gender"
          libelle="Sexe"
          segments={enOptions(LIBELLES_GENRE)}
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampDate
          nom="birth_date"
          libelle="Date de naissance"
          max={aujourdhui()}
        />
        <ChampTexte nom="birth_place" libelle="Lieu de naissance" facultatif />
      </RangeeChamps>
    </>
  );
}

/** Renseignements administratifs, tous facultatifs. */
export function ChampsComplementsEleve({
  children,
}: {
  children?: React.ReactNode;
}) {
  const { formState } = useFormContext<{ category_id: string }>();
  const categories = useCategories(formState.defaultValues?.category_id);
  return (
    <>
      {children}
      <ChampTexte nom="address" libelle="Adresse" facultatif />
      <RangeeChamps>
        <ChampTexte
          nom="phone"
          libelle="Téléphone de l'élève"
          type="tel"
          inputMode="tel"
          facultatif
        />
        <ChampTexte
          nom="email"
          libelle="E-mail de l'élève"
          type="email"
          inputMode="email"
          facultatif
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte nom="nationality" libelle="Nationalité" facultatif />
        <ChampTexte
          nom="permit_number"
          libelle="Numéro permanent"
          aide="Numéro attribué par l'administration scolaire."
          facultatif
        />
      </RangeeChamps>
      {categories.length > 0 ? (
        <ChampChoix
          nom="category_id"
          libelle="Catégorie"
          options={categories.map((categorie) => ({
            valeur: categorie.id,
            libelle: categorie.active
              ? categorie.name
              : `${categorie.name} (désactivée)`,
          }))}
          optionVide="Aucune"
          invite="Aucune"
          facultatif
        />
      ) : null}
      <ChampZoneTexte
        nom="notes"
        libelle="Observations internes"
        aide="Visibles du secrétariat et de la direction, jamais des familles ni des enseignants."
        lignes={3}
        facultatif
      />
    </>
  );
}

/** Bloc repliable : garde le parcours principal court. */
export function BlocRepliable({
  titre,
  children,
}: {
  titre: string;
  children: React.ReactNode;
}) {
  return (
    <details className="group">
      <summary className="inline-flex min-h-11 cursor-pointer list-none items-center gap-1.5 rounded-md text-small font-medium text-action md:min-h-9 [&::-webkit-details-marker]:hidden">
        <ChevronRight
          aria-hidden="true"
          className="size-4 group-open:rotate-90"
        />
        {titre}
      </summary>
      <div className="flex flex-col gap-4 pt-3">{children}</div>
    </details>
  );
}
