"use client";

/** Une fiche à la fois : la verser quand elle est restée due, ou signaler que
 * la banque a renvoyé son virement (US-14-05). */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { DialogueMotif } from "@/features/cash/motif";
import {
  ListeCoupee,
  MontantPaie,
  texteMontant,
} from "@/features/paie/affichage";
import {
  AvecModesDePaiement,
  ChampsPaiement,
  MOTIF_EXCEPTION,
  motifManquant,
  reglesPaiement,
  useRelecture,
  valeursPaiement,
  type ModePaiement,
} from "@/features/paie/paiement";
import { PieceDuVersement } from "@/features/paie/piece";
import { phraseRemise, phraseTauxDate } from "@/features/paie/remise";
import type {
  CycleDetail,
  FicheDeLigne,
  LignePaie,
  Tentative,
} from "@/features/paie/types";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";

const schema = z.object(reglesPaiement);

function FormulaireFiche({
  ligne,
  fiche,
  modes,
  exception,
  surFermeture,
}: {
  ligne: LignePaie;
  fiche: FicheDeLigne;
  modes: ModePaiement[];
  exception: boolean;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({ schema, valeurs: valeursPaiement(modes) });
  const verser = useEcriture<z.output<typeof schema>, FicheDeLigne>({
    chemin: `/payroll/payslips/${fiche.id}/payment`,
    corps: (valeurs) => valeurs,
    idempotente: true,
    invalide: ["/payroll"],
    succes: `Salaire de ${ligne.employee.display_name} versé.`,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.verser",
    "Le versement d'un salaire demande de confirmer votre identité.",
  );
  const apercu = `/payroll/payslips/${fiche.id}/payout`;
  const relire = useRelecture(apercu);
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={async (valeurs) => {
          if (motifManquant(exception, valeurs)) {
            formulaire.setError("exception_reason", {
              message: MOTIF_EXCEPTION,
            });
            return;
          }
          await relire(executer(() => verser.mutateAsync(valeurs)));
          surFermeture();
        }}
      >
        <dl className="flex justify-between gap-4 rounded-md bg-structure px-4 py-3 text-small">
          <dt className="text-texte-2">Net à verser</dt>
          <dd className="font-semibold tabular">
            {texteMontant(ligne.net_minor, ligne.currency)}
          </dd>
        </dl>
        <ChampsPaiement
          modes={modes}
          contrats={[ligne.currency]}
          apercu={apercu}
          titrePiece={`Preuve de paiement, ${ligne.employee.display_name}, fiche ${fiche.number}`}
          exception={exception}
        />
        <ActionsFormulaire
          libelle="Verser ce salaire"
          surAnnulation={surFermeture}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

function FeuilleFiche({
  ligne,
  exception,
  surFermeture,
}: {
  ligne: LignePaie | null;
  exception: boolean;
  surFermeture: () => void;
}) {
  const fiche = ligne?.payslip;
  return (
    <Sheet
      open={ligne !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent
        titre={ligne ? `Verser le salaire de ${ligne.employee.display_name}` : ""}
      >
        {ligne && fiche ? (
          <AvecModesDePaiement actif>
            {(modes) => (
              <FormulaireFiche
                ligne={ligne}
                fiche={fiche}
                modes={modes}
                exception={exception}
                surFermeture={surFermeture}
              />
            )}
          </AvecModesDePaiement>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

/** Somme partie dans une autre devise, et son taux : le suivant peut en avoir un autre. */
const sommeTentee = ({ exchange_rate, amount_minor, currency }: Tentative) =>
  exchange_rate
    ? ` (${texteMontant(amount_minor, currency)}, à ${phraseTauxDate(exchange_rate)})`
    : "";

/** Dernier virement qui n'a pas abouti, en une phrase. */
function dernierEchec(fiche: FicheDeLigne): string | null {
  const echec = fiche.payments.find(({ status }) => status === "failed");
  if (!echec) return null;
  const le = echec.failed_at ? `, le ${formatDate(echec.failed_at)}` : "";
  return `Virement ${echec.reference} non abouti${le} : ${echec.failure_reason}${sommeTentee(echec)}`;
}

/** Visible tant qu'il en reste : qui attend son salaire, pourquoi, et le verser. */
export function SectionRestesDus({ cycle }: { cycle: CycleDetail }) {
  const [aVerser, setAVerser] = React.useState<LignePaie | null>(null);
  const incomplet = cycle.status === "partially_paid";
  const lecture = useLecture<PageApi<LignePaie>>(
    incomplet ? `/payroll/runs/${cycle.id}/items` : null,
    { parametres: { payment_status: "pending", page_size: 100 } },
  );
  if (!incomplet) return null;
  const action = cycle.actions.pay_payslip;
  return (
    <SectionPage titre="Salaires à verser de nouveau">
      {action.reason ? (
        <p id="obstacle-fiches" className="text-small text-texte-2">
          {action.reason}
        </p>
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les salaires restés dus n'ont pas pu être chargés."
        chargement={<SkeletonTable rows={2} columns={3} />}
      >
        {(page) => (
          <>
            <ListeCoupee page={page}>
              Les autres suivront à mesure que ceux-ci sont versés.
            </ListeCoupee>
            <ul className="flex flex-col">
              {page.items.map((ligne) => (
                <li
                  key={ligne.id}
                  className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-3 text-small last:border-b-0"
                >
                  <Initiales nom={ligne.employee.display_name} />
                  <div className="min-w-0 flex-1 basis-60">
                    <p className="font-semibold">
                      {ligne.employee.display_name}
                    </p>
                    <p className="break-words text-texte-2">
                      {ligne.payslip ? dernierEchec(ligne.payslip) : null}
                    </p>
                  </div>
                  <span className="font-semibold">
                    <MontantPaie
                      valeur={ligne.net_minor}
                      devise={ligne.currency}
                    />
                  </span>
                  {action.visible ? (
                    <Button
                      variant="secondary"
                      disabled={!action.allowed}
                      aria-describedby={
                        action.reason ? "obstacle-fiches" : undefined
                      }
                      aria-label={`Verser le salaire de ${ligne.employee.display_name}`}
                      onClick={() => setAVerser(ligne)}
                    >
                      Verser
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          </>
        )}
      </EtatLecture>
      <FeuilleFiche
        ligne={aVerser}
        exception={action.exception === true}
        surFermeture={() => setAVerser(null)}
      />
    </SectionPage>
  );
}

/** Où en est le versement d'un employé, dans le détail de sa paie. */
export function EtatDuVersement({
  cycle,
  ligne,
  surFermeture,
}: {
  cycle: CycleDetail;
  ligne: LignePaie;
  /** Le détail ouvert est périmé dès que le versement change. */
  surFermeture: () => void;
}) {
  const [retour, setRetour] = React.useState(false);
  const fiche = ligne.payslip;
  const signaler = useEcriture<string, FicheDeLigne>({
    chemin: `/payroll/payslips/${fiche?.id}/payment/fail`,
    corps: (reason) => ({ reason }),
    idempotente: true,
    invalide: ["/payroll"],
    succes: `Le salaire de ${ligne.employee.display_name} est de nouveau à verser.`,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.verser",
    "Signaler un virement revenu demande de confirmer votre identité.",
  );
  if (!fiche) return null;
  const verse = fiche.payments.find(({ status }) => status === "paid");
  const action = cycle.actions.fail_payslip;
  return (
    <div className="flex flex-col gap-3 text-small">
      <p>
        {fiche.payment_status === "cancelled" ? "Fiche annulée. " : null}
        {verse
          ? `Versé le ${formatDate(verse.payment_date)}, ${verse.method}, référence ${verse.reference}.`
          : fiche.payment_status === "pending"
            ? "En attente de versement."
            : null}
      </p>
      {verse?.exchange_rate ? (
        <p>
          {phraseRemise(verse, {
            montant: ligne.net_minor,
            devise: ligne.currency,
          })}
        </p>
      ) : null}
      {verse?.exception_reason ? (
        <p className="text-texte-2">
          Versé par la personne qui a préparé la paie. Motif :{" "}
          {verse.exception_reason}
        </p>
      ) : null}
      <PieceDuVersement id={verse?.document_id} />
      {fiche.payments
        .filter(({ status }) => status === "failed")
        .map((tentative) => (
          <div key={tentative.id} className="flex flex-col items-start gap-2">
            <p className="text-texte-2">
              Virement {tentative.reference} non abouti :{" "}
              {tentative.failure_reason}
              {sommeTentee(tentative)}
            </p>
            {/* C'est elle que l'on montre à la banque. */}
            <PieceDuVersement
              id={tentative.document_id}
              reference={tentative.reference}
            />
          </div>
        ))}
      {verse && action.allowed && ligne.net_minor !== 0 ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => setRetour(true)}
        >
          Signaler un virement revenu
        </Button>
      ) : null}
      <DialogueMotif
        ouvert={retour}
        surFermeture={() => setRetour(false)}
        titre="Signaler un virement revenu"
        description={`Le salaire de ${ligne.employee.display_name} redevient dû, avances comprises. Vous pourrez le verser de nouveau.`}
        libelle="Ce que dit la banque"
        aide="L'employé apprend que son salaire reste dû, pas ce motif."
        action="Signaler le retour"
        surEnvoi={async (motif) => {
          await executer(() => signaler.mutateAsync(motif));
          surFermeture();
        }}
      />
      {dialogue}
    </div>
  );
}
