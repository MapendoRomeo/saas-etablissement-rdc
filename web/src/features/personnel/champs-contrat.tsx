"use client";

/** Champs d'un contrat, communs à la création d'employé et à sa fiche. */

import Link from "next/link";
import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ChampChoix,
  ChampDate,
  ChampMontant,
  ChampSegmente,
  ChampTexte,
  RangeeChamps,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import type { TypeContrat } from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  enUniteMineure,
  parseLocalizedNumber,
  type Currency,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";

export const DEVISES = [
  { valeur: "USD", libelle: "USD" },
  { valeur: "CDF", libelle: "CDF" },
];

/** Volume horaire facultatif : « 17,5 » → « 17.5 », vide → `null`. */
export const heuresOptionnelles = z
  .string()
  .refine((saisie) => {
    if (saisie.trim() === "") return true;
    const valeur = parseLocalizedNumber(saisie);
    return (
      valeur !== null &&
      valeur > 0 &&
      valeur <= 60 &&
      Number.isInteger(Math.round(valeur * 100) / 10)
    );
  }, "Indiquez de 0,1 à 60 heures, avec une décimale au plus.")
  .transform((saisie) =>
    saisie.trim() === "" ? null : saisie.trim().replace(",", "."),
  );

export const SALAIRE_INVALIDE: Record<Currency, string> = {
  USD: "Indiquez un montant valide.",
  CDF: "Indiquez un montant en francs, sans centimes.",
};

export const enDevise = (devise: string): Currency =>
  devise === "CDF" ? "CDF" : "USD";

/** Salaire saisi, en unité mineure ; `null` si la saisie est invalide. */
export const lireSalaire = (saisie: string, devise: string) =>
  enUniteMineure(saisie, enDevise(devise));

/** Types usuels, proposés en un geste tant que l'école ne les a pas. */
const USUELS = [
  { code: "CDI", name: "Contrat à durée indéterminée" },
  { code: "CDD", name: "Contrat à durée déterminée" },
  { code: "VACATION", name: "Vacation" },
];

/**
 * De quoi compléter la liste sans quitter le contrat : les types usuels qui manquent,
 * et l'écran où se gèrent les autres. Un type que l'école a désactivé ne revient pas.
 */
function AjoutTypes({ types }: { types: readonly TypeContrat[] }) {
  const { peut } = usePermissions();
  const creer = useEcriture<(typeof USUELS)[number], TypeContrat>({
    chemin: "/staff/contract-types",
    invalide: ["/staff/contract-types"],
    succes: (type) => `Type de contrat ajouté : ${type.name}.`,
  });
  const redaction = peut("contract.create");
  const manquants = redaction
    ? USUELS.filter(({ code }) => !types.some((type) => type.code === code))
    : [];
  const boutons = manquants.map((type) => (
    <Button
      key={type.code}
      size="sm"
      variant="secondary"
      disabled={creer.isPending}
      onClick={() => creer.mutate(type)}
    >
      Ajouter {type.code}
    </Button>
  ));
  const erreur = creer.error ? (
    <AlerteErreur titre={creer.error.message} />
  ) : null;
  if (types.length === 0) {
    return (
      <Alerte
        ton="info"
        titre="Aucun type de contrat n'est encore défini."
        action={
          redaction ? (
            <div className="flex flex-wrap gap-2">{boutons}</div>
          ) : undefined
        }
      >
        <p>Ajoutez ceux que votre établissement utilise.</p>
        {erreur}
      </Alerte>
    );
  }
  if (!redaction) return null;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2 text-small text-texte-2">
        <span>Un autre type ?</span>
        {boutons}
        <Link
          href="/configuration/listes"
          target="_blank"
          className="font-medium text-action underline-offset-4 hover:underline"
        >
          Gérer les types de contrat
          <span className="sr-only"> (nouvel onglet)</span>
        </Link>
      </div>
      {erreur}
    </div>
  );
}

/**
 * `prefixe` distingue ces champs quand le formulaire en contient d'autres ;
 * `salaireFacultatif` : modification par qui ne voit pas le montant en place.
 */
export function ChampsContrat({
  prefixe = "",
  salaireFacultatif = false,
}: {
  prefixe?: string;
  salaireFacultatif?: boolean;
}) {
  const types = useLecture<{ items: TypeContrat[] }>("/staff/contract-types");
  const devise = enDevise(String(useWatch({ name: `${prefixe}currency` })));
  const actuel = String(useWatch({ name: `${prefixe}contract_type_id` }) ?? "");
  // Un type désactivé reste affiché sur le contrat qui le porte déjà.
  const proposes = (types.data?.items ?? []).filter(
    (type) => type.active || type.id === actuel,
  );
  return (
    <>
      {types.error ? (
        <AlerteErreur
          titre={types.error.message}
          requestId={types.error.requestId}
          action={
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void types.refetch()}
            >
              Réessayer
            </Button>
          }
        />
      ) : null}
      {types.data?.items.length === 0 ? <AjoutTypes types={[]} /> : null}
      <ChampChoix
        nom={`${prefixe}contract_type_id`}
        libelle="Type de contrat"
        options={proposes.map(({ id, name }) => ({ valeur: id, libelle: name }))}
      />
      {types.data?.items.length ? (
        <AjoutTypes types={types.data.items} />
      ) : null}
      <RangeeChamps>
        <ChampDate nom={`${prefixe}start_date`} libelle="Début du contrat" />
        <ChampDate
          nom={`${prefixe}end_date`}
          libelle="Fin du contrat"
          aide="Vide pour une durée indéterminée."
          facultatif
        />
      </RangeeChamps>
      <ChampTexte
        nom={`${prefixe}weekly_hours`}
        libelle="Heures par semaine"
        inputMode="decimal"
        aide="Comparées aux heures de cours confiées."
        facultatif
        className="[&_input]:max-w-45"
      />
      <div className="flex flex-wrap items-start gap-4">
        <ChampMontant
          nom={`${prefixe}base_salary`}
          libelle="Salaire de base mensuel"
          devise={devise}
          facultatif={salaireFacultatif}
          aide={
            salaireFacultatif
              ? "Vide, le salaire déjà saisi est conservé."
              : undefined
          }
          className="w-full max-w-60"
        />
        <ChampSegmente
          nom={`${prefixe}currency`}
          libelle="Devise"
          segments={DEVISES}
        />
      </div>
    </>
  );
}
