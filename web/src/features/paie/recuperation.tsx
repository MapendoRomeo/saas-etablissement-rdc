"use client";

/** Sommes à récupérer après l'annulation d'une paie versée ou un trop-perçu :
 * le total, ce qui l'est déjà, et le remboursement noté avec sa référence
 * (US-14-07). */

import * as React from "react";
import Link from "next/link";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampMontant,
  ChampTexte,
  Formulaire,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { Avancement } from "@/components/patterns/avancement";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  ListeCoupee,
  MontantPaie,
  texteMontant,
} from "@/features/paie/affichage";
import type { Avance, CycleDetail, Recuperation } from "@/features/paie/types";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { aujourdhui, enUniteMineure, formatDate } from "@/lib/format";

const schema = z.object({
  amount: z.string().trim().min(1, "Indiquez le montant rendu."),
  repaid_on: dateRequise(),
  reference: texteRequis("Indiquez la référence du remboursement.", 100),
});

function FormulaireRemboursement({
  avance,
  surFermeture,
}: {
  avance: Avance;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { amount: "", repaid_on: aujourdhui(), reference: "" },
  });
  const rembourser = useEcriture<Record<string, unknown>, Avance>({
    chemin: `/payroll/advances/${avance.id}/repay`,
    idempotente: true,
    invalide: ["/payroll"],
    succes: "Remboursement noté.",
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "paie.rembourser",
    "Noter un remboursement demande de confirmer votre identité.",
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        correspondances={{ amount_minor: "amount" }}
        surEnvoi={async ({ amount, ...saisie }) => {
          const amount_minor = enUniteMineure(amount, avance.currency);
          if (!amount_minor) {
            formulaire.setError("amount", {
              message: `Indiquez un montant valide en ${avance.currency}.`,
            });
            return;
          }
          await executer(() =>
            rembourser.mutateAsync({ ...saisie, amount_minor }),
          );
          surFermeture();
        }}
      >
        <dl className="flex justify-between gap-4 rounded-md bg-structure px-4 py-3 text-small">
          <dt className="text-texte-2">Reste à rendre</dt>
          <dd className="font-semibold tabular">
            {texteMontant(avance.remaining_minor, avance.currency)}
          </dd>
        </dl>
        <ChampMontant
          nom="amount"
          libelle="Montant rendu"
          devise={avance.currency}
        />
        <ChampDate nom="repaid_on" libelle="Rendu le" max={aujourdhui()} />
        <ChampTexte
          nom="reference"
          libelle="Référence"
          aide="Reçu de caisse ou virement reçu."
          maxLength={100}
        />
        <p className="text-small text-texte-2">
          Ce qui n&apos;est pas rendu continue d&apos;être retenu sur les
          prochaines paies.
        </p>
        <ActionsFormulaire
          libelle="Noter le remboursement"
          surAnnulation={surFermeture}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function FeuilleRemboursement({
  avance,
  surFermeture,
}: {
  avance: Avance | null;
  surFermeture: () => void;
}) {
  return (
    <Sheet
      open={avance !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent
        titre={
          avance ? `Remboursement de ${avance.employee.display_name}` : ""
        }
        description={avance?.reason}
      >
        {avance ? (
          <FormulaireRemboursement
            avance={avance}
            surFermeture={surFermeture}
          />
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

const personnes = (nombre: number) =>
  `${nombre} employé${nombre > 1 ? "s" : ""}`;

/** « 950,00 USD », ou le nombre d'employés quand le montant est masqué. */
const total = ({ amount_minor, currency, employee_count }: Recuperation) =>
  amount_minor === null
    ? `ce qu'ont reçu ${personnes(employee_count)}`
    : `${texteMontant(amount_minor, currency)} (${personnes(employee_count)})`;

function SommeParDevise({ somme }: { somme: Recuperation }) {
  const { currency, amount_minor, recovered_minor, repaid_minor } = somme;
  if (amount_minor === null || recovered_minor === null) {
    return (
      <p className="text-small">
        {personnes(somme.employee_count)} en {currency}, montants masqués pour
        votre rôle.
      </p>
    );
  }
  const phrase = `${texteMontant(recovered_minor, currency)} récupérés sur ${texteMontant(amount_minor, currency)}`;
  return (
    <div className="flex flex-col gap-2 text-small">
      <Avancement fait={recovered_minor} total={amount_minor} libelle={phrase} />
      <p>
        <strong className="font-semibold">{phrase}</strong>
        {repaid_minor
          ? `, dont ${texteMontant(repaid_minor, currency)} remboursés`
          : null}
        . Reste {texteMontant(somme.remaining_minor, currency)}.
      </p>
    </div>
  );
}

export function SectionRecuperation({ cycle }: { cycle: CycleDetail }) {
  const [choisie, setChoisie] = React.useState<Avance | null>(null);
  // Les dettes portent le cycle inverse ; un correctif porte les siennes.
  const porteur = cycle.reversal?.id ?? cycle.id;
  const demandee =
    (cycle.reversal?.status ?? cycle.status) === "calculated" &&
    (cycle.reversal !== null || cycle.reverses_run_id !== null);
  const concerne = cycle.recovery.length > 0;
  const lecture = useLecture<PageApi<Avance>>(
    concerne && !demandee ? "/payroll/advances" : null,
    { parametres: { origin_run_id: porteur, page_size: 100 } },
  );
  if (!concerne) return null;
  if (demandee) {
    return (
      <Alerte ton="attention" titre="Des salaires de cette paie sont déjà versés">
        Si l&apos;annulation est approuvée, il faudra récupérer{" "}
        {cycle.recovery.map(total).join(" et ")}, par retenue sur les paies
        suivantes ou par remboursement.
      </Alerte>
    );
  }
  return (
    <SectionPage titre="Sommes à récupérer">
      <div className="flex max-w-fiche flex-col gap-5">
        {cycle.recovery.map((somme) => (
          <SommeParDevise key={somme.currency} somme={somme} />
        ))}
      </div>
      <EtatLecture
        lecture={lecture}
        titreErreur="Le détail des sommes n'a pas pu être chargé."
        chargement={<SkeletonTable rows={2} columns={3} />}
      >
        {(page) => (
          <>
            <ListeCoupee page={page}>
              <Link
                href="/personnel/paie/rubriques?onglet=avances"
                className="text-action underline-offset-4 hover:underline"
              >
                Chercher les autres dans les avances
              </Link>
            </ListeCoupee>
            <ul className="flex flex-col">
              {page.items.map((avance) => (
                <li
                  key={avance.id}
                  className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-3 text-small last:border-b-0"
                >
                  <Initiales nom={avance.employee.display_name} />
                  <div className="min-w-0 flex-1 basis-60">
                    <p className="font-semibold">
                      {avance.employee.display_name}
                    </p>
                    <p className="text-texte-2">
                      {avance.status === "repaid"
                        ? "Entièrement récupéré"
                        : "Retenu sur les prochaines paies"}
                      {avance.repayments.map(
                        ({ reference, repaid_on }) =>
                          ` · rendu le ${formatDate(repaid_on)}, référence ${reference}`,
                      )}
                    </p>
                  </div>
                  <span>
                    Reste{" "}
                    <strong className="font-semibold">
                      <MontantPaie
                        valeur={avance.remaining_minor}
                        devise={avance.currency}
                      />
                    </strong>
                  </span>
                  {avance.can_repay ? (
                    <Button
                      variant="secondary"
                      aria-label={`Noter un remboursement de ${avance.employee.display_name}`}
                      onClick={() => setChoisie(avance)}
                    >
                      Noter un remboursement
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          </>
        )}
      </EtatLecture>
      <FeuilleRemboursement
        avance={choisie}
        surFermeture={() => setChoisie(null)}
      />
    </SectionPage>
  );
}
