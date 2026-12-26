"use client";

/**
 * Réglages de la plateforme (FR-SAAS-006) : chacun a un effet, dit sous son champ. Le
 * compte où payer et l'adresse où écrire en font partie : l'identité se confirme.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  emailOptionnel,
  entierRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { CHEMIN_REGLAGES, type Reglages } from "@/features/plateforme/donnees";
import { ErreurApi, useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";

const schema = z.object({
  publisher_name: texteRequis("Indiquez le nom qui figure sur les factures.", 120),
  publisher_details: texteOptionnel(500),
  support_email: emailOptionnel(),
  default_trial_days: entierRequis("Indiquez un nombre de jours, de 0 à 365.", 0, 365),
  default_grace_days: entierRequis("Indiquez un nombre de jours, de 0 à 180.", 0, 180),
  support_max_minutes: entierRequis(
    "Indiquez une durée de 15 à 480 minutes.",
    15,
    480,
  ),
});

function FormulaireReglages({
  reglages,
  surConflit,
}: {
  reglages: Reglages;
  /** Dit si la saisie vient d'être refusée parce qu'une autre l'a devancée. */
  surConflit: (devance: boolean) => void;
}) {
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      publisher_name: reglages.publisher_name,
      publisher_details: reglages.publisher_details ?? "",
      support_email: reglages.support_email ?? "",
      default_trial_days: String(reglages.default_trial_days),
      default_grace_days: String(reglages.default_grace_days),
      support_max_minutes: String(reglages.support_max_minutes),
    },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, Reglages>({
    methode: "PUT",
    chemin: CHEMIN_REGLAGES,
    corps: (saisie) => ({ ...saisie, version: reglages.version }),
    invalide: [CHEMIN_REGLAGES, "/platform/plans", "/platform/support"],
    succes: "Réglages enregistrés.",
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "platform.settings",
    "Pour changer ces réglages, confirmez que c'est bien vous.",
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={async (saisie) => {
          surConflit(false);
          try {
            await executer(() => enregistrer.mutateAsync(saisie));
          } catch (erreur) {
            // Quelqu'un d'autre a enregistré : ses valeurs s'affichent, rien n'est écrasé.
            if (erreur instanceof ErreurApi && erreur.code === "VERSION_CONFLICT") {
              surConflit(true);
              await invalider(CHEMIN_REGLAGES);
              return;
            }
            throw erreur;
          }
        }}
      >
        <SectionPage titre="Sur les factures et les reçus">
          <ChampTexte
            nom="publisher_name"
            libelle="Nom de l'éditeur"
            aide="En tête des factures et des reçus d'abonnement."
            maxLength={120}
          />
          <ChampZoneTexte
            nom="publisher_details"
            libelle="Adresse et mentions"
            lignes={3}
            aide="Adresse, numéro d'impôt, compte où payer. Imprimé sous le nom."
            maxLength={500}
            facultatif
          />
          <ChampTexte
            nom="support_email"
            libelle="Adresse de contact"
            type="email"
            aide="Donnée aux écoles : sur leurs factures, leur écran d'abonnement et l'avis d'une suspension."
            maxLength={254}
            facultatif
          />
        </SectionPage>
        <SectionPage titre="Pour les prochaines offres">
          <RangeeChamps>
            <ChampTexte
              nom="default_trial_days"
              libelle="Essai proposé, en jours"
              inputMode="numeric"
              aide="Rempli d'avance quand vous créez une offre."
            />
            <ChampTexte
              nom="default_grace_days"
              libelle="Délai de grâce proposé, en jours"
              inputMode="numeric"
              aide="Rempli d'avance. Les offres existantes ne changent pas."
            />
          </RangeeChamps>
        </SectionPage>
        <SectionPage titre="Pour le support">
          <ChampTexte
            nom="support_max_minutes"
            libelle="Durée la plus longue d'un accès, en minutes"
            inputMode="numeric"
            aide="Une demande plus longue est refusée. Les accès déjà accordés ne changent pas."
          />
        </SectionPage>
        <ActionsFormulaire libelle="Enregistrer les réglages" />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function EcranReglages() {
  const lecture = useLecture<Reglages>(CHEMIN_REGLAGES);
  const [devance, setDevance] = React.useState(false);
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage titre="Paramètres" contexte="Communs à toute la plateforme" />
      {devance ? (
        <Alerte
          ton="attention"
          titre="Une autre personne vient de changer ces réglages."
        >
          Les valeurs affichées sont les siennes ; votre saisie n&apos;a pas été
          enregistrée.
        </Alerte>
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les réglages n'ont pas pu être chargés."
      >
        {(reglages) => (
          // Une nouvelle version recharge les champs.
          <FormulaireReglages
            key={reglages.version}
            reglages={reglages}
            surConflit={setDevance}
          />
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
