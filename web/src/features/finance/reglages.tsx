"use client";

/**
 * Règles de l'école sur ses finances : textes imprimés sur les factures et les
 * reçus (FR-FIN-021), et accord de deux personnes pour une grosse dépense
 * (FR-FIN-015).
 */

import * as React from "react";
import { Pencil } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampInterrupteur,
  ChampMontant,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import { enSaisie, enUniteMineure, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import type { ReglagesFinances } from "@/features/finance/types";

const CHEMIN = "/finance/settings";
/** L'auteur d'une dépense ne l'approuve pas : il en faut deux autres. */
const PERSONNES_MIN = 3;

/** Relit les règles quand un collègue les a changées entre-temps. */
function useEcritureRegles<TCorps>(
  partie: string,
  corps: (saisie: TCorps) => unknown,
  surFin: () => void,
) {
  const invalider = useInvalider();
  const ecriture = useEcriture<TCorps, ReglagesFinances>({
    methode: "PUT",
    chemin: `${CHEMIN}/${partie}`,
    corps,
    invalide: [CHEMIN],
    succes: "Règles enregistrées.",
    apresSucces: surFin,
  });
  return async (saisie: TCorps) => {
    try {
      return await ecriture.mutateAsync(saisie);
    } catch (erreur) {
      void invalider(CHEMIN);
      throw erreur;
    }
  };
}

const schemaMentions = z.object({
  payment_terms: z.string().trim().max(500, "500 caractères au maximum."),
  bank_details: z.string().trim().max(500, "500 caractères au maximum."),
  footer: z.string().trim().max(200, "200 caractères au maximum."),
});

function FormulaireMentions({
  regles,
  surFin,
}: {
  regles: ReglagesFinances;
  surFin: () => void;
}) {
  // Version lue à l'ouverture : relue en cours de saisie, elle cacherait ce
  // qu'un collègue vient d'écrire.
  const [version] = React.useState(regles.version);
  const formulaire = useFormulaire({
    schema: schemaMentions,
    valeurs: {
      payment_terms: regles.payment_terms ?? "",
      bank_details: regles.bank_details ?? "",
      footer: regles.footer ?? "",
    },
  });
  const enregistrer = useEcritureRegles<z.output<typeof schemaMentions>>(
    "mentions",
    (saisie) => ({ ...saisie, version }),
    surFin,
  );
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer}>
      <ChampZoneTexte
        nom="payment_terms"
        libelle="Conditions de paiement"
        facultatif
        lignes={4}
        maxLength={500}
        aide="Par exemple : où payer, à quelles heures, ce qui n'est pas remboursé."
      />
      <ChampZoneTexte
        nom="bank_details"
        libelle="Coordonnées bancaires"
        facultatif
        lignes={4}
        maxLength={500}
        aide="Banque, numéro de compte, numéro de mobile money."
      />
      <ChampZoneTexte
        nom="footer"
        libelle="Bas de page"
        facultatif
        lignes={2}
        maxLength={200}
      />
      <ActionsFormulaire
        libelle="Enregistrer les textes"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function FormulaireAccords({
  regles,
  surFin,
}: {
  regles: ReglagesFinances;
  surFin: () => void;
}) {
  const [version] = React.useState(regles.version);
  const devise = regles.base_currency;
  const schema = z
    .object({ actif: z.boolean(), seuil: z.string() })
    .superRefine(({ actif, seuil }, contexte) => {
      if (actif && !enUniteMineure(seuil, devise)) {
        contexte.addIssue({
          code: "custom",
          path: ["seuil"],
          message: "Indiquez un montant valide.",
        });
      }
    });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      actif: regles.expense_threshold_minor !== null,
      seuil:
        regles.expense_threshold_minor === null
          ? ""
          : enSaisie(regles.expense_threshold_minor, devise),
    },
  });
  const actif = useWatch({ control: formulaire.control, name: "actif" });
  const enregistrer = useEcritureRegles<z.output<typeof schema>>(
    "expense-approval",
    (saisie) => ({
      threshold_minor: saisie.actif
        ? enUniteMineure(saisie.seuil, devise)
        : null,
      version,
    }),
    surFin,
  );
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer}
      correspondances={{ threshold_minor: "seuil" }}
    >
      <ChampInterrupteur
        nom="actif"
        libelle="Demander l'accord de deux personnes au-delà d'un montant"
      />
      {actif ? (
        <ChampMontant
          nom="seuil"
          libelle="Montant"
          devise={devise}
          aide="Une dépense dans l'autre devise compte pour son équivalent."
          className="w-60"
        />
      ) : null}
      <p className="text-small text-texte-2">
        La règle vaut pour les dépenses soumises ensuite.
      </p>
      <ActionsFormulaire
        libelle="Enregistrer la règle"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

const texteOuRien = (texte: string | null) =>
  texte ? (
    <span className="whitespace-pre-line">{texte}</span>
  ) : (
    <span className="text-texte-2">Aucun texte</span>
  );

function Regles({ regles }: { regles: ReglagesFinances }) {
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState<"mentions" | "accords" | null>(
    null,
  );
  const fermer = () => setOuvert(null);
  const seuil = regles.expense_threshold_minor;
  const direction = peut("tenant.settings.update");
  const troisPersonnes = regles.expense_managers >= PERSONNES_MIN;
  const modifier = (quoi: "mentions" | "accords", libelle: string) => (
    <Button
      variant="secondary"
      aria-label={libelle}
      onClick={() => setOuvert(quoi)}
    >
      <Pencil aria-hidden="true" className="size-4.5" />
      Modifier
    </Button>
  );
  return (
    <div className="flex max-w-fiche flex-col gap-8">
      <SectionPage
        titre="Textes des factures et des reçus"
        aide="Un document déjà remis garde ses textes : un changement vaut pour les suivants."
        actions={
          peut("fee.manage")
            ? modifier("mentions", "Modifier les textes")
            : undefined
        }
      >
        <ListeDefinitions
          elements={[
            {
              libelle: "Conditions de paiement",
              valeur: texteOuRien(regles.payment_terms),
            },
            {
              libelle: "Coordonnées bancaires",
              valeur: texteOuRien(regles.bank_details),
            },
            { libelle: "Bas de page", valeur: texteOuRien(regles.footer) },
          ]}
        />
      </SectionPage>
      <SectionPage
        titre="Dépenses importantes"
        actions={
          direction && (troisPersonnes || seuil !== null)
            ? modifier("accords", "Modifier la règle des dépenses")
            : undefined
        }
      >
        <p className="text-small">
          {seuil === null
            ? "Une dépense demande l'accord d'une personne, différente de celle qui l'a saisie, quel que soit son montant."
            : `Au-delà de ${formatMontant(seuil, regles.base_currency)}, une dépense demande l'accord de deux personnes, en plus de celle qui l'a saisie.`}
        </p>
        {direction && !troisPersonnes ? (
          <Alerte
            ton={seuil === null ? undefined : "attention"}
            titre={
              seuil === null
                ? "Demander deux accords suppose trois personnes chargées des dépenses."
                : "Il n'y a plus assez de personnes pour donner deux accords."
            }
          >
            {regles.expense_managers === 1
              ? "Votre école en a une."
              : `Votre école en a ${regles.expense_managers}.`}{" "}
            Donnez le rôle de comptable à une autre personne depuis « Utilisateurs
            ».
          </Alerte>
        ) : null}
        {direction ? null : (
          <p className="text-small text-texte-2">
            La direction de l&apos;école choisit cette règle.
          </p>
        )}
      </SectionPage>
      <Sheet
        open={ouvert !== null}
        onOpenChange={(suite) => {
          if (!suite) fermer();
        }}
      >
        {ouvert === "mentions" ? (
          <SheetContent
            titre="Textes des factures et des reçus"
            description="Ils s'impriment sur les documents remis à partir de maintenant."
          >
            <FormulaireMentions regles={regles} surFin={fermer} />
          </SheetContent>
        ) : ouvert === "accords" ? (
          <SheetContent
            titre="Dépenses importantes"
            description="Qui saisit une dépense ne l'approuve jamais."
          >
            <FormulaireAccords regles={regles} surFin={fermer} />
          </SheetContent>
        ) : null}
      </Sheet>
    </div>
  );
}

export function ReglesFinances() {
  const lecture = useLecture<ReglagesFinances>(CHEMIN);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les règles n'ont pas pu être chargées."
    >
      {(regles) => <Regles regles={regles} />}
    </EtatLecture>
  );
}
