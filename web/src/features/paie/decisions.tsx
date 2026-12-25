"use client";

/** Approbation et versement d'un cycle (UX-HR-06, US-14-04, US-14-05). */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { texteMontant } from "@/features/paie/affichage";
import type { CycleDetail } from "@/features/paie/types";
import { ErreurApi, useEcriture, useLecture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";

/** Ce qui va être décidé : période, effectif et montant par devise. */
function Recapitulatif({ cycle }: { cycle: CycleDetail }) {
  return (
    <dl className="flex flex-col gap-1.5 rounded-md bg-structure px-4 py-3 text-small">
      <div className="flex justify-between gap-4">
        <dt className="text-texte-2">Période</dt>
        <dd>{cycle.period_label}</dd>
      </div>
      <div className="flex justify-between gap-4">
        <dt className="text-texte-2">Employés payés</dt>
        <dd className="tabular">{cycle.employee_count}</dd>
      </div>
      {cycle.totals_visible ? (
        cycle.totals.map((total) => (
          <div key={total.currency} className="flex justify-between gap-4">
            <dt className="text-texte-2">Net en {total.currency}</dt>
            <dd className="font-semibold tabular">
              {texteMontant(total.net_minor, total.currency)}
            </dd>
          </div>
        ))
      ) : (
        <div className="flex justify-between gap-4">
          <dt className="text-texte-2">Montants</dt>
          <dd>Masqués pour votre rôle</dd>
        </div>
      )}
    </dl>
  );
}

const schemaApprobation = z.object({
  exception_reason: z
    .string()
    .trim()
    .max(500, "500 caractères au maximum."),
});

function FormulaireApprobation({
  cycle,
  surFermeture,
}: {
  cycle: CycleDetail;
  surFermeture: () => void;
}) {
  // L'exception n'est demandée que si l'API la réclame (BR-PAY-05).
  const [exception, setException] = React.useState(false);
  const formulaire = useFormulaire({
    schema: schemaApprobation,
    valeurs: { exception_reason: "" },
  });
  const approuver = useEcriture<string, CycleDetail>({
    chemin: `/payroll/runs/${cycle.id}/approve`,
    corps: (motif) => ({
      version: cycle.version,
      exception_reason: motif || null,
    }),
    invalide: ["/payroll/runs"],
    succes: "Cycle approuvé.",
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.approuver",
    "L'approbation d'une paie demande de confirmer votre identité.",
  );
  const envoyer = async ({
    exception_reason,
  }: z.output<typeof schemaApprobation>) => {
    try {
      await executer(() => approuver.mutateAsync(exception_reason));
    } catch (erreur) {
      if (
        erreur instanceof ErreurApi &&
        erreur.code === "PAYROLL_APPROVER_BENEFICIARY"
      ) {
        setException(true);
        // Le champ n'apparaît qu'ensuite : le détail qui le vise répéterait le
        // message sous un nom technique.
        const { statut, code, message, requestId } = erreur;
        throw new ErreurApi({ statut, code, message, details: [], requestId });
      }
      throw erreur;
    }
    surFermeture();
  };
  return (
    <>
      <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
        <Recapitulatif cycle={cycle} />
        {cycle.warning_count > 0 ? (
          <Alerte
            ton="attention"
            titre={`${cycle.warning_count} point${cycle.warning_count > 1 ? "s" : ""} à vérifier`}
          >
            Relisez-les avant d&apos;approuver : ils n&apos;empêchent pas
            l&apos;approbation.
          </Alerte>
        ) : null}
        {exception ? (
          <ChampZoneTexte
            nom="exception_reason"
            libelle="Motif de l'exception"
            aide="Il est inscrit au journal d'audit et visible sur le cycle."
            lignes={3}
            maxLength={500}
          />
        ) : null}
        <ActionsFormulaire
          libelle="Approuver le cycle"
          libelleEnCours="Approbation…"
          surAnnulation={surFermeture}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function DialogueApprobation({
  cycle,
  ouvert,
  surFermeture,
}: {
  cycle: CycleDetail;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  return (
    <Dialog
      open={ouvert}
      onOpenChange={(prochain) => {
        if (!prochain) surFermeture();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Approuver le cycle de paie</DialogTitle>
          <DialogDescription>
            Une fois approuvé, le cycle ne se modifie plus. Une autre personne
            enregistrera le versement.
          </DialogDescription>
        </DialogHeader>
        <FormulaireApprobation cycle={cycle} surFermeture={surFermeture} />
      </DialogContent>
    </Dialog>
  );
}

type ModePaiement = { id: string; name: string; active: boolean };

const schemaVersement = z.object({
  payment_method_id: choixRequis("Choisissez le mode de paiement."),
  payment_date: dateRequise("Indiquez la date du versement."),
  reference: texteRequis("Indiquez la référence du versement.", 100),
});

function FormulaireVersement({
  cycle,
  modes,
  surFermeture,
}: {
  cycle: CycleDetail;
  modes: ModePaiement[];
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaVersement,
    valeurs: {
      payment_method_id: modes.length === 1 ? modes[0]!.id : "",
      payment_date: aujourdhui(),
      reference: "",
    },
  });
  const verser = useEcriture<z.output<typeof schemaVersement>, CycleDetail>({
    chemin: `/payroll/runs/${cycle.id}/pay`,
    corps: (valeurs) => ({ ...valeurs, version: cycle.version }),
    idempotente: true,
    invalide: ["/payroll"],
    succes: "Versement enregistré. Les fiches de paie sont disponibles.",
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.verser",
    "Le versement d'une paie demande de confirmer votre identité.",
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={async (valeurs) => {
          await executer(() => verser.mutateAsync(valeurs));
          surFermeture();
        }}
      >
        <Recapitulatif cycle={cycle} />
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
        <p className="text-small text-texte-2">
          Un cycle ne se verse qu&apos;une fois. Les avances sont imputées et
          les fiches de paie numérotées à ce moment.
        </p>
        <ActionsFormulaire
          libelle="Enregistrer le versement"
          surAnnulation={surFermeture}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function FeuilleVersement({
  cycle,
  ouverte,
  surFermeture,
}: {
  cycle: CycleDetail;
  ouverte: boolean;
  surFermeture: () => void;
}) {
  const modes = useLecture<{ items: ModePaiement[] }>(
    ouverte ? "/finance/payment-methods" : null,
  );
  return (
    <Sheet
      open={ouverte}
      onOpenChange={(prochain) => {
        if (!prochain) surFermeture();
      }}
    >
      <SheetContent titre="Enregistrer le versement des salaires">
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
          {({ items }) => (
            <FormulaireVersement
              cycle={cycle}
              modes={items.filter(({ active }) => active)}
              surFermeture={surFermeture}
            />
          )}
        </EtatLecture>
      </SheetContent>
    </Sheet>
  );
}
