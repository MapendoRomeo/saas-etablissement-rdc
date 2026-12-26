"use client";

/**
 * Sortie d'argent : versement d'un remboursement approuvé ou paiement d'une
 * dépense approuvée. Même saisie : mode, puis caisse ou référence.
 */

import * as React from "react";
import Link from "next/link";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import type { Currency } from "@/lib/format";
import type { Caisse, ModePaiement } from "@/features/cash/types";

export type SaisieVersement = {
  payment_method_id: string;
  cash_register_id: string | null;
  reference: string | null;
  /** Remboursement seulement : la personne qui reçoit l'argent. */
  beneficiary_name?: string;
};

export type FormulaireVersementProps = {
  devise: Currency;
  /** Nom proposé de la personne remboursée ; absent, l'écran ne le demande pas. */
  beneficiaire?: string;
  libelle: string;
  surEnvoi: (saisie: SaisieVersement) => Promise<unknown>;
  surAnnulation: () => void;
};

export function FormulaireVersement(props: FormulaireVersementProps) {
  const modes = useLecture<{ items: ModePaiement[] }>("/finance/payment-methods", {
    parametres: { active: true },
  });
  const caisses = useLecture<{ items: Caisse[] }>("/finance/cash-registers", {
    parametres: { active: true },
    fraicheur: 0,
  });
  return (
    <EtatLecture lecture={modes}>
      {({ items }) => (
        <EtatLecture lecture={caisses}>
          {({ items: toutes }) => (
            <Saisie
              {...props}
              modes={items}
              caisses={toutes.filter(
                (c) => c.currency === props.devise && c.open_session,
              )}
            />
          )}
        </EtatLecture>
      )}
    </EtatLecture>
  );
}

function Saisie({
  devise,
  beneficiaire,
  libelle,
  surEnvoi,
  surAnnulation,
  modes,
  caisses,
}: FormulaireVersementProps & {
  modes: readonly ModePaiement[];
  caisses: readonly Caisse[];
}) {
  const schema = z
    .object({
      payment_method_id: choixRequis("Choisissez un mode de paiement."),
      cash_register_id: z.string(),
      reference: z.string().trim().max(100, "100 caractères au maximum."),
      beneficiary_name:
        beneficiaire === undefined
          ? z.string()
          : texteRequis("Indiquez à qui l'argent est remis.", 150),
    })
    .superRefine((saisie, contexte) => {
      const mode = modes.find((m) => m.id === saisie.payment_method_id);
      if (mode?.kind === "cash" && saisie.cash_register_id === "") {
        contexte.addIssue({
          code: "custom",
          path: ["cash_register_id"],
          message: "Choisissez une caisse ouverte.",
        });
      }
      if (mode?.requires_reference && saisie.reference === "") {
        contexte.addIssue({
          code: "custom",
          path: ["reference"],
          message: "Indiquez la référence de l'opération.",
        });
      }
    });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      payment_method_id: modes[0]?.id ?? "",
      cash_register_id: caisses[0]?.id ?? "",
      reference: "",
      beneficiary_name: beneficiaire ?? "",
    },
  });
  const modeId = useWatch({ control: formulaire.control, name: "payment_method_id" });
  const mode = modes.find((m) => m.id === modeId);
  const especes = mode?.kind === "cash";
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) =>
        surEnvoi({
          payment_method_id: saisie.payment_method_id,
          cash_register_id: especes ? saisie.cash_register_id : null,
          reference: saisie.reference || null,
          ...(beneficiaire === undefined
            ? {}
            : { beneficiary_name: saisie.beneficiary_name }),
        })
      }
    >
      <ChampChoix
        nom="payment_method_id"
        libelle="Mode de paiement"
        options={modes.map((m) => ({ valeur: m.id, libelle: m.name }))}
      />
      {especes && caisses.length > 0 ? (
        <ChampChoix
          nom="cash_register_id"
          libelle="Caisse"
          options={caisses.map((c) => ({ valeur: c.id, libelle: c.name }))}
        />
      ) : null}
      {especes && caisses.length === 0 ? (
        <Alerte
          ton="attention"
          titre={`Aucune caisse en ${devise} n'est ouverte.`}
          action={
            <Button asChild variant="secondary">
              <Link href="/finances/caisse">Ouvrir une caisse</Link>
            </Button>
          }
        />
      ) : null}
      <ChampTexte
        nom="reference"
        libelle="Référence de l'opération"
        facultatif={!mode?.requires_reference}
        maxLength={100}
      />
      {beneficiaire === undefined ? null : (
        <ChampTexte
          nom="beneficiary_name"
          libelle="Remis à"
          aide="Ce nom figure sur le reçu du remboursement."
          maxLength={150}
        />
      )}
      <ActionsFormulaire
        libelle={libelle}
        surAnnulation={surAnnulation}
        desactive={especes && caisses.length === 0}
      />
    </Formulaire>
  );
}
