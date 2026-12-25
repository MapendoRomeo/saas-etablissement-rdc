"use client";

/**
 * Actions sur l'inscription d'un élève : entrer dans une classe, en changer,
 * quitter l'établissement, terminer l'année.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  dateRequise,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  LECTURES_ELEVES,
  optionsClasses,
  useClasses,
} from "@/features/eleves/donnees";
import type {
  ClassRef,
  Inscription,
  LigneInscription,
} from "@/features/eleves/types";
import { ErreurApi, useEcriture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import { useAnnee } from "@/lib/session";

const datePassee = (message: string) =>
  dateRequise(message).refine(
    (date) => date <= aujourdhui(),
    "La date ne peut pas être dans le futur.",
  );

/**
 * Une classe pleine se confirme : le premier refus affiche l'effectif, le
 * second envoi dépasse la capacité en connaissance de cause. Choisir une autre
 * classe efface l'accord donné.
 */
function useDepassement(classeId: string) {
  const [refus, setRefus] = React.useState<{
    classeId: string;
    message: string;
  } | null>(null);
  const avertissement = refus?.classeId === classeId ? refus.message : null;
  return {
    avertissement,
    confirme: avertissement !== null,
    intercepter(erreur: unknown) {
      if (erreur instanceof ErreurApi && erreur.code === "CLASS_FULL") {
        setRefus({ classeId, message: erreur.message });
        return;
      }
      throw erreur;
    },
  };
}

type FenetreProps = {
  titre: string;
  description?: React.ReactNode;
  surFermeture: () => void;
  children: React.ReactNode;
};

/** Dialogue ouvert tant qu'il est monté ; Radix rend le focus à la fermeture. */
export function Fenetre({
  titre,
  description,
  surFermeture,
  children,
}: FenetreProps) {
  return (
    <Dialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <DialogContent {...(description ? {} : { "aria-describedby": undefined })}>
        <DialogHeader>
          <DialogTitle>{titre}</DialogTitle>
          {description ? (
            <DialogDescription>{description}</DialogDescription>
          ) : null}
        </DialogHeader>
        {children}
      </DialogContent>
    </Dialog>
  );
}

const schemaInscrire = z.object({
  class_id: choixRequis("Choisissez la classe."),
  enrollment_date: datePassee("Indiquez la date d'inscription."),
});

export function DialogueInscrire({
  eleve,
  surFermeture,
}: {
  eleve: { id: string; display_name: string };
  surFermeture: () => void;
}) {
  const { annee } = useAnnee();
  const { classes } = useClasses();
  const formulaire = useFormulaire({
    schema: schemaInscrire,
    valeurs: { class_id: "", enrollment_date: aujourdhui() },
  });
  const depassement = useDepassement(formulaire.watch("class_id"));
  const inscrire = useEcriture<
    z.output<typeof schemaInscrire> & { confirm_capacity: boolean },
    LigneInscription
  >({
    chemin: "/enrollments",
    corps: (saisie) => ({ ...saisie, student_id: eleve.id }),
    invalide: LECTURES_ELEVES,
    succes: (inscription) =>
      `${eleve.display_name} est inscrit en ${inscription.class.display_name}.`,
    apresSucces: surFermeture,
  });
  return (
    <Fenetre
      titre={`Inscrire ${eleve.display_name}`}
      description={annee ? `Année ${annee.name}` : undefined}
      surFermeture={surFermeture}
    >
      <Formulaire
        formulaire={formulaire}
        surEnvoi={(saisie) =>
          inscrire
            .mutateAsync({ ...saisie, confirm_capacity: depassement.confirme })
            .catch(depassement.intercepter)
        }
      >
        <ChampChoix
          nom="class_id"
          libelle="Classe"
          options={optionsClasses(classes)}
          invite="Choisir la classe"
        />
        <ChampDate
          nom="enrollment_date"
          libelle="Date d'inscription"
          max={aujourdhui()}
        />
        {depassement.avertissement ? (
          <Alerte ton="attention" titre="Classe complète">
            {depassement.avertissement}
          </Alerte>
        ) : null}
        <ActionsFormulaire
          libelle={
            depassement.confirme ? "Inscrire quand même" : "Inscrire l'élève"
          }
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}

const schemaChanger = z.object({
  class_id: choixRequis("Choisissez la nouvelle classe."),
  effective_date: datePassee("Indiquez la date d'effet."),
  reason: texteRequis("Indiquez le motif du changement.", 500),
});

type InscriptionCiblee = Pick<Inscription, "id" | "class" | "version"> & {
  academic_year: { id: string; name: string };
};

export function DialogueChangerClasse({
  eleve,
  inscription,
  surFermeture,
}: {
  eleve: { display_name: string };
  inscription: InscriptionCiblee;
  surFermeture: () => void;
}) {
  const { classes } = useClasses(inscription.academic_year.id);
  const formulaire = useFormulaire({
    schema: schemaChanger,
    valeurs: { class_id: "", effective_date: aujourdhui(), reason: "" },
  });
  const depassement = useDepassement(formulaire.watch("class_id"));
  const changer = useEcriture<
    z.output<typeof schemaChanger> & { confirm_capacity: boolean },
    { class: ClassRef }
  >({
    chemin: `/enrollments/${inscription.id}/change-class`,
    corps: (saisie) => ({ ...saisie, version: inscription.version }),
    invalide: LECTURES_ELEVES,
    succes: (reponse) =>
      `${eleve.display_name} est passé en ${reponse.class.display_name}.`,
    apresSucces: surFermeture,
  });
  return (
    <Fenetre
      titre={`Changer ${eleve.display_name} de classe`}
      description={`Actuellement en ${inscription.class.display_name}. Les notes et présences déjà saisies restent dans son dossier.`}
      surFermeture={surFermeture}
    >
      <Formulaire
        formulaire={formulaire}
        surEnvoi={(saisie) =>
          changer
            .mutateAsync({ ...saisie, confirm_capacity: depassement.confirme })
            .catch(depassement.intercepter)
        }
      >
        <ChampChoix
          nom="class_id"
          libelle="Nouvelle classe"
          options={optionsClasses(classes, inscription.class.id)}
          invite="Choisir la classe"
        />
        <ChampDate
          nom="effective_date"
          libelle="Date d'effet"
          max={aujourdhui()}
        />
        <ChampZoneTexte nom="reason" libelle="Motif" lignes={2} />
        {depassement.avertissement ? (
          <Alerte ton="attention" titre="Classe complète">
            {depassement.avertissement}
          </Alerte>
        ) : null}
        <ActionsFormulaire
          libelle={
            depassement.confirme ? "Changer quand même" : "Changer de classe"
          }
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}

export type Sortie = "transfer" | "withdraw" | "complete";

const SORTIES: Record<
  Sortie,
  {
    titre: (nom: string) => string;
    description: string;
    libelleDate: string;
    libelleMotif: string;
    aideMotif?: string;
    action: string;
    succes: (nom: string) => string;
  }
> = {
  transfer: {
    titre: (nom) => `Transférer ${nom}`,
    description:
      "L'élève part dans un autre établissement. Son inscription se termine ; son dossier, ses notes et ses paiements sont conservés.",
    libelleDate: "Date de départ",
    libelleMotif: "Motif et établissement d'accueil",
    action: "Enregistrer le transfert",
    succes: (nom) => `Le transfert de ${nom} est enregistré.`,
  },
  withdraw: {
    titre: (nom) => `Retirer ${nom}`,
    description:
      "L'élève quitte l'établissement en cours d'année. Son dossier, ses notes et ses paiements sont conservés.",
    libelleDate: "Date de départ",
    libelleMotif: "Motif du départ",
    action: "Enregistrer le départ",
    succes: (nom) => `Le départ de ${nom} est enregistré.`,
  },
  complete: {
    titre: (nom) => `Terminer l'inscription de ${nom}`,
    description:
      "L'année est finie pour cet élève. Il reste actif et pourra être réinscrit.",
    libelleDate: "Date de fin",
    libelleMotif: "Observation",
    action: "Terminer l'inscription",
    succes: (nom) => `L'inscription de ${nom} est terminée.`,
  },
};

export function DialogueSortie({
  eleve,
  inscription,
  sortie,
  surFermeture,
}: {
  eleve: { display_name: string };
  inscription: InscriptionCiblee;
  sortie: Sortie;
  surFermeture: () => void;
}) {
  const textes = SORTIES[sortie];
  const facultatif = sortie === "complete";
  const schema = z.object({
    exit_date: datePassee("Indiquez la date."),
    reason: facultatif
      ? texteOptionnel(500)
      : texteRequis("Indiquez le motif du départ.", 500),
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: { exit_date: aujourdhui(), reason: "" },
  });
  const enregistrer = useEcriture<z.output<typeof schema>>({
    chemin: `/enrollments/${inscription.id}/${sortie}`,
    corps: (saisie) => ({ ...saisie, version: inscription.version }),
    invalide: LECTURES_ELEVES,
    succes: textes.succes(eleve.display_name),
    apresSucces: surFermeture,
  });
  return (
    <Fenetre
      titre={textes.titre(eleve.display_name)}
      description={textes.description}
      surFermeture={surFermeture}
    >
      <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
        <ChampDate
          nom="exit_date"
          libelle={textes.libelleDate}
          max={aujourdhui()}
        />
        <ChampZoneTexte
          nom="reason"
          libelle={textes.libelleMotif}
          lignes={3}
          facultatif={facultatif}
        />
        <ActionsFormulaire
          libelle={textes.action}
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}
