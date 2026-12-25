"use client";

/** Saisie commune aux versements : tout un cycle, ou une fiche restée due. */

import * as React from "react";
import { z } from "zod";
import {
  ChampChoix,
  ChampDate,
  ChampRecherche,
  ChampTexte,
  choixRequis,
  dateRequise,
  texteRequis,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import type { DocumentRecu } from "@/features/documents/types";
import { useLecture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import { usePermissions } from "@/lib/session";

export type ModePaiement = { id: string; name: string; active: boolean };

export const reglesPaiement = {
  payment_method_id: choixRequis("Choisissez le mode de paiement."),
  payment_date: dateRequise("Indiquez la date du versement."),
  reference: texteRequis("Indiquez la référence du versement.", 100),
  document_id: z.string().transform((id) => id || null),
};

export const valeursPaiement = (modes: readonly ModePaiement[]) => ({
  payment_method_id: modes.length === 1 ? modes[0]!.id : "",
  payment_date: aujourdhui(),
  reference: "",
  document_id: "",
});

export function ChampsPaiement({ modes }: { modes: readonly ModePaiement[] }) {
  const { peut } = usePermissions();
  return (
    <>
      <ChampChoix
        nom="payment_method_id"
        libelle="Mode de paiement"
        options={modes.map(({ id, name }) => ({ valeur: id, libelle: name }))}
      />
      <ChampDate
        nom="payment_date"
        libelle="Date du versement"
        max={aujourdhui()}
      />
      <ChampTexte
        nom="reference"
        libelle="Référence"
        aide="Ordre de virement, bordereau ou pièce de caisse."
        maxLength={100}
      />
      {peut("document.read") ? (
        <ChampRecherche<DocumentRecu>
          nom="document_id"
          libelle="Pièce justificative"
          facultatif
          aide="Un bordereau ou un avis de la banque, déjà déposé dans les documents de l'école."
          chemin="/documents"
          parametres={{ owner_type: "school" }}
          cleDe={(document) => document.id}
          libelleDe={(document) => document.title}
          detailDe={(document) => document.category_label}
          invite="Rechercher un document"
        />
      ) : null}
    </>
  );
}

/** Modes de paiement actifs ; sans eux, aucun versement ne peut être saisi. */
export function AvecModesDePaiement({
  actif,
  children,
}: {
  actif: boolean;
  children: (modes: ModePaiement[]) => React.ReactNode;
}) {
  const modes = useLecture<{ items: ModePaiement[] }>(
    actif ? "/finance/payment-methods" : null,
  );
  return (
    <EtatLecture
      lecture={modes}
      titreErreur="Les modes de paiement n'ont pas pu être chargés."
      estVide={({ items }) => items.every(({ active }) => !active)}
      vide={
        <Alerte ton="attention" titre="Aucun mode de paiement actif">
          Ajoutez-en un dans la configuration des finances, puis revenez
          enregistrer ce versement.
        </Alerte>
      }
    >
      {({ items }) => children(items.filter(({ active }) => active))}
    </EtatLecture>
  );
}
