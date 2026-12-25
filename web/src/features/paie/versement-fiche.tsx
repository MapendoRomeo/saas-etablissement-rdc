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
import { MontantPaie, texteMontant } from "@/features/paie/affichage";
import {
  AvecModesDePaiement,
  ChampsPaiement,
  reglesPaiement,
  valeursPaiement,
  type ModePaiement,
} from "@/features/paie/paiement";
import type {
  CycleDetail,
  FicheDeLigne,
  LignePaie,
} from "@/features/paie/types";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";

const schema = z.object(reglesPaiement);

function FormulaireFiche({
  ligne,
  fiche,
  modes,
  surFermeture,
}: {
  ligne: LignePaie;
  fiche: FicheDeLigne;
  modes: ModePaiement[];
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
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={async (valeurs) => {
          await executer(() => verser.mutateAsync(valeurs));
          surFermeture();
        }}
      >
        <dl className="flex justify-between gap-4 rounded-md bg-structure px-4 py-3 text-small">
          <dt className="text-texte-2">Net à verser</dt>
          <dd className="font-semibold tabular">
            {texteMontant(ligne.net_minor, ligne.currency)}
          </dd>
        </dl>
        <ChampsPaiement modes={modes} />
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
  surFermeture,
}: {
  ligne: LignePaie | null;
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
                surFermeture={surFermeture}
              />
            )}
          </AvecModesDePaiement>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

/** Dernier virement qui n'a pas abouti, en une phrase. */
function dernierEchec(fiche: FicheDeLigne): string | null {
  const echec = fiche.payments.find(({ status }) => status === "failed");
  if (!echec) return null;
  const le = echec.failed_at ? `, le ${formatDate(echec.failed_at)}` : "";
  return `Virement ${echec.reference} non abouti${le} : ${echec.failure_reason}`;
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
        {({ items }) => (
          <ul className="flex flex-col">
            {items.map((ligne) => (
              <li
                key={ligne.id}
                className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-3 text-small last:border-b-0"
              >
                <Initiales nom={ligne.employee.display_name} />
                <div className="min-w-0 flex-1 basis-60">
                  <p className="font-semibold">{ligne.employee.display_name}</p>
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
        )}
      </EtatLecture>
      <FeuilleFiche ligne={aVerser} surFermeture={() => setAVerser(null)} />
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
      {fiche.payments
        .filter(({ status }) => status === "failed")
        .map((tentative) => (
          <p key={tentative.id} className="text-texte-2">
            Virement {tentative.reference} non abouti :{" "}
            {tentative.failure_reason}
          </p>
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
        aide="L'employé ne voit pas ce motif : sa fiche indique seulement « En attente de versement »."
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
