"use client";

/** Fiche de paie imprimable et liste des fiches de l'utilisateur (UX-PAY-03). */

import { ApercuDocument } from "@/components/patterns/apercu-document";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { Alerte } from "@/components/patterns/alerte";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Tableau } from "@/components/patterns/tableau";
import { MontantPaie, texteVersement } from "@/features/paie/affichage";
import { PieceDuVersement } from "@/features/paie/piece";
import { phraseRemise } from "@/features/paie/remise";
import { DetailRubriques, TotauxPaie } from "@/features/paie/tableau-paie";
import type { Fiche, MaFiche } from "@/features/paie/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";

export function EcranFiche({
  id,
  parent,
}: {
  id: string;
  /** Écran d'où l'on vient : le cycle, ou ses propres fiches. */
  parent?: { href: string; libelle: string };
}) {
  const lecture = useLecture<Fiche>(`/payroll/payslips/${id}`);
  if (!lecture.data) {
    return (
      <CorpsPage largeur="fiche">
        <EntetePage titre="Fiche de paie" parent={parent} />
        <EtatLecture
          lecture={lecture}
          titreErreur="Cette fiche n'a pas pu être chargée."
          chargement={<SkeletonTable rows={6} columns={2} />}
        >
          {() => null}
        </EtatLecture>
      </CorpsPage>
    );
  }
  const fiche = lecture.data;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre={`Fiche de paie, ${fiche.run.period_label.toLowerCase()}`}
        parent={
          parent ?? {
            href: `/personnel/paie/${fiche.run.id}`,
            libelle: fiche.run.period_label,
          }
        }
        contexte={[
          fiche.number,
          texteVersement(fiche.payment_status, fiche.payment?.date),
          fiche.payment?.method,
          fiche.payment ? `référence ${fiche.payment.reference}` : null,
        ]}
        actions={<PieceDuVersement id={fiche.payment?.document_id} />}
      />
      {fiche.cancelled_on ? (
        <Alerte
          ton="attention"
          titre={`Fiche annulée le ${formatDate(fiche.cancelled_on)}`}
        >
          Cette paie ne compte plus.
          {fiche.payment
            ? " La somme déjà versée est retenue sur les paies suivantes."
            : null}
        </Alerte>
      ) : null}
      <div className="grid gap-8 xl:grid-cols-[22rem_minmax(0,1fr)]">
        <div className="flex flex-col gap-6">
          {/* Le net d'abord : c'est ce que l'on vient lire. */}
          <section
            aria-label="Net à payer"
            className="flex flex-col gap-6 rounded-xl bg-rose p-5 text-encre-rose"
          >
            <div className="flex items-center gap-3">
              <Initiales
                nom={fiche.employee.display_name}
                className="bg-fond text-texte-1"
              />
              <div className="flex min-w-0 flex-col">
                <p className="text-headline font-semibold break-words">
                  {fiche.employee.display_name}
                </p>
                <p className="text-caption">
                  {[
                    fiche.employee.function_title,
                    fiche.employee.employee_number,
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </p>
              </div>
            </div>
            <div className="flex flex-col">
              <p className="text-small font-semibold">Net à payer</p>
              <GrandChiffre>
                {formatMontant(fiche.totals.net_minor, fiche.currency)}
              </GrandChiffre>
              {fiche.currency !== fiche.base_currency ? (
                <p className="text-caption">
                  Équivalent :{" "}
                  {formatMontant(
                    fiche.totals.base_net_minor,
                    fiche.base_currency,
                  )}
                  , au taux figé de la paie.
                </p>
              ) : null}
              {fiche.payment?.exchange_rate ? (
                <p className="mt-3 border-t border-current/15 pt-3 text-small">
                  {phraseRemise(fiche.payment, {
                    montant: fiche.totals.net_minor,
                    devise: fiche.currency,
                  })}
                </p>
              ) : null}
            </div>
          </section>
          <SectionPage titre="Détail du calcul">
            <DetailRubriques lignes={fiche.lines} devise={fiche.currency} />
            <dl className="flex flex-col gap-2 rounded-lg bg-structure px-4 py-3.5 text-small font-semibold">
              <TotauxPaie totaux={fiche.totals} devise={fiche.currency} />
            </dl>
          </SectionPage>
        </div>
        <ApercuDocument
          chemin={`/payroll/payslips/${id}/pdf`}
          titre={`Fiche de paie ${fiche.number}`}
          nomFichier={`${fiche.number}.pdf`}
          // Au téléphone, un PDF intégré reste souvent blanc : le détail est
          // déjà écrit ci-dessus, le document se télécharge.
          className="max-md:[&>[role=status]]:hidden max-md:[&>iframe]:hidden max-md:[&>p]:hidden"
        />
      </div>
    </CorpsPage>
  );
}

export function EcranMesFiches() {
  const lecture = useLecture<{ items: MaFiche[] }>("/payroll/me/payslips");
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Mes fiches de paie" />
      <EtatLecture
        lecture={lecture}
        titreErreur="Vos fiches n'ont pas pu être chargées."
        chargement={<SkeletonTable rows={6} columns={4} />}
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Vous n'avez pas encore de fiche de paie."
            description="Une fiche apparaît ici quand l'école verse la paie du mois."
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Mes fiches de paie"
            lignes={items}
            cle={(fiche) => fiche.id}
            href={(fiche) => `/compte/fiches-de-paie/${fiche.id}`}
            colonnes={[
              {
                cle: "period",
                titre: "Période",
                rendu: (f) => f.period_label,
              },
              { cle: "number", titre: "Numéro", rendu: (f) => f.number },
              {
                cle: "payment_date",
                titre: "Versement",
                rendu: (f) => texteVersement(f.payment_status, f.payment_date),
              },
              {
                cle: "net",
                titre: "Net",
                alignement: "droite",
                mobile: "valeur",
                rendu: (f) => (
                  <MontantPaie valeur={f.net_minor} devise={f.currency} />
                ),
              },
            ]}
          />
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
