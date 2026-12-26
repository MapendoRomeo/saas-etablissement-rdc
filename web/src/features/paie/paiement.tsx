"use client";

/** Saisie commune aux versements : tout un cycle, ou une fiche restée due. */

import * as React from "react";
import { z } from "zod";
import {
  ChampChoix,
  ChampDate,
  ChampTexte,
  ChampZoneTexte,
  choixOptionnel,
  choixRequis,
  dateRequise,
  texteOptionnel,
  texteRequis,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ChampPiece, pieceOptionnelle } from "@/features/paie/piece";
import { ChampDevise, tauxAffiche } from "@/features/paie/remise";
import { ErreurApi, useInvalider, useLecture } from "@/lib/api/requetes";
import { aujourdhui, type Currency } from "@/lib/format";

export type ModePaiement = { id: string; name: string; active: boolean };

export const reglesPaiement = {
  payment_method_id: choixRequis("Choisissez le mode de paiement."),
  payment_date: dateRequise("Indiquez la date du versement."),
  reference: texteRequis("Indiquez la référence du versement.", 100),
  document_id: pieceOptionnelle(),
  currency: choixOptionnel(),
  exchange_rate_id: tauxAffiche(),
  exception_reason: texteOptionnel(500),
};

export type SaisiePaiement = z.output<
  z.ZodObject<typeof reglesPaiement>
>;

export const valeursPaiement = (modes: readonly ModePaiement[]) => ({
  payment_method_id: modes.length === 1 ? modes[0]!.id : "",
  payment_date: aujourdhui(),
  reference: "",
  document_id: "",
  currency: "",
  exchange_rate_id: "",
  exception_reason: "",
});

export function ChampsPaiement({
  modes,
  contrats,
  apercu,
  titrePiece,
  exception,
}: {
  modes: readonly ModePaiement[];
  /** Devises des contrats payés par ce versement. */
  contrats: readonly Currency[];
  /** Chemin d'API de l'aperçu, voir `ChampDevise`. */
  apercu: string;
  titrePiece: string;
  /** L'auteur verse faute de troisième personne (BR-PAY-05). */
  exception: boolean;
}) {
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
      <ChampDevise contrats={contrats} chemin={apercu} />
      <ChampTexte
        nom="reference"
        libelle="Référence"
        aide="Ordre de virement, bordereau ou pièce de caisse."
        maxLength={100}
      />
      <ChampPiece
        aide="Bordereau ou avis de la banque. Seules les personnes qui voient les salaires l'ouvrent."
        rangement={{ type: "school", id: null, titre: titrePiece }}
        recherche={{ owner_type: "school" }}
      />
      {exception ? (
        <>
          <Alerte
            ton="attention"
            titre="Vous versez une paie que vous avez préparée"
          >
            Une paie passe par trois personnes : une la prépare, une autre
            l&apos;approuve, une troisième la verse. Votre école n&apos;a pas
            trois personnes habilitées : vous pouvez la verser vous-même, avec
            un motif inscrit au journal et signalé au propriétaire de
            l&apos;école.
          </Alerte>
          <ChampZoneTexte
            nom="exception_reason"
            libelle="Motif de l'exception"
            aide="Il reste visible sur la paie."
            lignes={2}
            maxLength={500}
          />
        </>
      ) : null}
    </>
  );
}

/** Motif de l'exception absent ou trop court ; le dit sous son champ. */
export const motifManquant = (
  exception: boolean,
  { exception_reason }: Pick<SaisiePaiement, "exception_reason">,
) => exception && (exception_reason ?? "").length < 10;

export const MOTIF_EXCEPTION = "Expliquez l'exception en 10 caractères au moins.";

/**
 * Relit la somme et le taux quand un autre taux vient d'être validé : le message de
 * l'API demande de les relire avant d'enregistrer.
 */
export function useRelecture(apercu: string) {
  const invalider = useInvalider();
  return async (versement: Promise<unknown>) => {
    try {
      await versement;
    } catch (erreur) {
      if (
        erreur instanceof ErreurApi &&
        erreur.code === "EXCHANGE_RATE_CHANGED"
      ) {
        void invalider(apercu);
      }
      throw erreur;
    }
  };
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
