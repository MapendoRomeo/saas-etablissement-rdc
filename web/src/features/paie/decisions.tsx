"use client";

/** Approbation et versement d'un cycle (UX-HR-06, US-14-04, US-14-05). */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampInterrupteur,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ChampRechercheListe } from "@/components/patterns/liste";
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
import {
  AvecModesDePaiement,
  ChampsPaiement,
  reglesPaiement,
  valeursPaiement,
  type ModePaiement,
} from "@/features/paie/paiement";
import type { CycleDetail, LignePaie } from "@/features/paie/types";
import {
  ErreurApi,
  useEcriture,
  useLecture,
  type PageApi,
} from "@/lib/api/requetes";

/** Ce qui va être décidé : période, effectif et montant par devise. */
function Recapitulatif({ cycle }: { cycle: CycleDetail }) {
  return (
    <dl className="flex flex-col gap-1.5 rounded-md bg-structure px-4 py-3 text-small">
      <div className="flex justify-between gap-4">
        <dt className="text-texte-2">Période</dt>
        <dd>{cycle.period_label}</dd>
      </div>
      <div className="flex justify-between gap-4">
        <dt className="text-texte-2">
          {cycle.reverses_run_id ? "Employés concernés" : "Employés payés"}
        </dt>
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
  const inverse = cycle.reverses_run_id !== null;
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
    invalide: ["/payroll"],
    succes: inverse ? "Annulation approuvée." : "Cycle approuvé.",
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
          libelle={inverse ? "Approuver l'annulation" : "Approuver le cycle"}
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
          <DialogTitle>
            {cycle.reverses
              ? "Approuver l'annulation de cette paie"
              : "Approuver le cycle de paie"}
          </DialogTitle>
          <DialogDescription>
            {cycle.reverses
              ? "La paie d'origine est annulée aussitôt, définitivement. Ses avances redeviennent dues, et ce qui a déjà été versé est à récupérer."
              : "Une fois approuvé, le cycle ne se modifie plus. Une autre personne enregistrera le versement."}
          </DialogDescription>
        </DialogHeader>
        <FormulaireApprobation cycle={cycle} surFermeture={surFermeture} />
      </DialogContent>
    </Dialog>
  );
}

const schemaVersement = z
  .object({
    ...reglesPaiement,
    avec_refus: z.boolean(),
    refus: z.record(
      z.string(),
      z.object({ coche: z.boolean().optional(), motif: z.string().optional() }),
    ),
  })
  .superRefine(({ avec_refus, refus }, contexte) => {
    if (!avec_refus) return;
    for (const [id, { coche, motif }] of Object.entries(refus)) {
      if (coche && (motif ?? "").trim().length < 3) {
        contexte.addIssue({
          code: "custom",
          path: ["refus", id, "motif"],
          message: "Indiquez ce que dit la banque.",
        });
      }
    }
  });

/** Employés dont la banque a refusé le virement : leur salaire reste dû. */
function VirementsRefuses({ cycle }: { cycle: CycleDetail }) {
  const [recherche, setRecherche] = React.useState("");
  const refus = (useWatch({ name: "refus" }) ?? {}) as Record<
    string,
    { coche?: boolean }
  >;
  const lecture = useLecture<PageApi<LignePaie>>(
    `/payroll/runs/${cycle.id}/items`,
    { parametres: { q: recherche, page_size: 100 }, garderPrecedent: true },
  );
  return (
    <fieldset className="flex flex-col gap-3">
      <legend className="sr-only">Virements refusés</legend>
      {cycle.employee_count > 10 ? (
        <ChampRechercheListe
          valeur={recherche}
          surChangement={setRecherche}
          invite="Rechercher un employé"
        />
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les employés de ce cycle n'ont pas pu être chargés."
      >
        {({ items }) => (
          <ul className="flex max-h-96 flex-col gap-3 overflow-y-auto">
            {items
              // Un net nul ne donne lieu à aucun virement.
              .filter(({ net_minor }) => net_minor !== 0)
              .map(({ id, employee }) => (
                <li key={id} className="flex flex-col gap-2">
                  <ChampCase
                    nom={`refus.${id}.coche`}
                    libelle={employee.display_name}
                  />
                  {refus[id]?.coche ? (
                    <ChampTexte
                      nom={`refus.${id}.motif`}
                      libelle={`Motif du refus, ${employee.display_name}`}
                      maxLength={300}
                      className="pl-8"
                    />
                  ) : null}
                </li>
              ))}
          </ul>
        )}
      </EtatLecture>
    </fieldset>
  );
}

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
    valeurs: { ...valeursPaiement(modes), avec_refus: false, refus: {} },
  });
  const verser = useEcriture<z.output<typeof schemaVersement>, CycleDetail>({
    chemin: `/payroll/runs/${cycle.id}/pay`,
    corps: ({ avec_refus, refus, ...paiement }) => ({
      ...paiement,
      version: cycle.version,
      failures: avec_refus
        ? Object.entries(refus)
            .filter(([, { coche }]) => coche)
            .map(([item_id, { motif = "" }]) => ({ item_id, reason: motif }))
        : [],
    }),
    idempotente: true,
    invalide: ["/payroll"],
    succes: "Versement enregistré. Les fiches de paie sont disponibles.",
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.verser",
    "Le versement d'une paie demande de confirmer votre identité.",
  );
  const { avec_refus: avecRefus, refus = {} } = formulaire.watch();
  // Le serveur nomme un refus par son rang dans l'envoi, l'écran par l'employé.
  const correspondances = Object.fromEntries(
    Object.keys(refus)
      .filter((id) => refus[id]?.coche)
      .flatMap((id, rang) => [
        [`failures.${rang}.item_id`, `refus.${id}.coche`],
        [`failures.${rang}.reason`, `refus.${id}.motif`],
      ]),
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        correspondances={correspondances}
        surEnvoi={async (valeurs) => {
          await executer(() => verser.mutateAsync(valeurs));
          surFermeture();
        }}
      >
        <Recapitulatif cycle={cycle} />
        <ChampsPaiement modes={modes} />
        <ChampInterrupteur
          nom="avec_refus"
          libelle="La banque a refusé des virements"
          aide="Ces salaires restent dus ; les autres sont versés."
        />
        {avecRefus ? <VirementsRefuses cycle={cycle} /> : null}
        <p className="text-small text-texte-2">
          Un cycle ne se verse qu&apos;une fois. Les fiches de paie sont
          numérotées et les avances imputées à ce moment ; celles d&apos;un
          salaire refusé, à son versement.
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
  return (
    <Sheet
      open={ouverte}
      onOpenChange={(prochain) => {
        if (!prochain) surFermeture();
      }}
    >
      <SheetContent titre="Enregistrer le versement des salaires">
        <AvecModesDePaiement actif={ouverte}>
          {(modes) => (
            <FormulaireVersement
              cycle={cycle}
              modes={modes}
              surFermeture={surFermeture}
            />
          )}
        </AvecModesDePaiement>
      </SheetContent>
    </Sheet>
  );
}
