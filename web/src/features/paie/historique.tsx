"use client";

/**
 * Historique de paie d'un employé (FR-PAY-007, UC-HR-004), sur sa fiche : mois par
 * mois, ce qu'il a touché et ce qui a changé dans ses contrats et son salaire.
 */

import * as React from "react";
import Link from "next/link";
import { FilePen, FilePlus2, FileX2, type LucideIcon } from "lucide-react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { MontantPaie, texteMontant } from "@/features/paie/affichage";
import type { MoisDePaie } from "@/features/paie/types";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate, formatLongDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** Une année tient sur une page. */
const PAR_PAGE = 12;

/** « 2026-12 » → « Décembre 2026 ». */
function nomDuMois(mois: string): string {
  const texte = formatLongDate(`${mois}-15`).replace(/^\d+\S*\s/, "");
  return texte.charAt(0).toUpperCase() + texte.slice(1);
}

type Paye = MoisDePaie["pays"][number];
type Changement = MoisDePaie["changes"][number];

/** Où en est cette paie, et la devise remise si elle n'est pas celle du contrat. */
function suiteDe(paye: Paye): string {
  switch (paye.payment_status) {
    case "cancelled":
      return "Annulée";
    case "pending":
      return "En attente de versement";
    case "paid":
      return [
        paye.payment_date ? `Versée le ${formatDate(paye.payment_date)}` : "Versée",
        paye.paid_currency !== paye.currency
          ? `${texteMontant(paye.paid_minor, paye.paid_currency)} remis`
          : null,
      ]
        .filter(Boolean)
        .join(", ");
    default:
      return "Approuvée, à verser";
  }
}

const CHANGEMENTS: Record<
  Changement["kind"],
  { icone: LucideIcon; phrase: (changement: Changement) => string }
> = {
  contract_started: {
    icone: FilePlus2,
    phrase: ({ contract_type, to_minor, currency }) =>
      `Contrat « ${contract_type} », ${texteMontant(to_minor, currency)} par mois`,
  },
  contract_ended: {
    icone: FileX2,
    phrase: ({ contract_type }) => `Fin du contrat « ${contract_type} »`,
  },
  salary_changed: {
    icone: FilePen,
    phrase: ({ from_minor, to_minor, currency, reason }) =>
      `Salaire de ${texteMontant(from_minor, currency)} à ${texteMontant(to_minor, currency)}${reason ? `. ${reason}` : ""}`,
  },
};

/** Du brut au net, en une ligne : tout ce qui les sépare, correctif compris. */
function calculDe(paye: Paye): string {
  const montant = (valeur: number) => texteMontant(valeur, paye.currency);
  const retenues = paye.deductions_minor + paye.advances_minor;
  return [
    `Brut ${montant(paye.gross_minor)}`,
    retenues > 0 && `retenues et avances ${montant(-retenues)}`,
    paye.already_settled_minor > 0 &&
      `déjà réglé ${montant(-paye.already_settled_minor)}`,
    paye.overpaid_minor > 0 &&
      `trop-perçu ${montant(paye.overpaid_minor)}, à retenir ensuite`,
  ]
    .filter(Boolean)
    .join(", ");
}

function LignePaye({ paye }: { paye: Paye }) {
  const titre = paye.correction ? "Paie corrective" : "Paie";
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
      <div className="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
        {paye.payslip_id ? (
          <Link
            href={`/personnel/paie/fiches/${paye.payslip_id}`}
            className="self-start font-medium text-action hover:underline"
          >
            {titre}, fiche {paye.number}
          </Link>
        ) : (
          <Link
            href={`/personnel/paie/${paye.run_id}`}
            className="self-start font-medium text-action hover:underline"
          >
            {titre}
          </Link>
        )}
        <span className="text-texte-2">{calculDe(paye)}</span>
        <span className="text-texte-2">
          {suiteDe(paye)}
          {paye.contract_type ? null : " · Versement exceptionnel, sans contrat"}
        </span>
      </div>
      <span className="font-semibold">
        <MontantPaie valeur={paye.net_minor} devise={paye.currency} />
      </span>
    </div>
  );
}

function Mois({ mois }: { mois: MoisDePaie }) {
  return (
    <li className="flex flex-col gap-2.5 border-b border-separateur py-4 text-small first:pt-0 last:border-b-0 last:pb-0">
      <h3 className="font-semibold">{nomDuMois(mois.month)}</h3>
      {mois.changes.map((changement, rang) => {
        const { icone: Icone, phrase } = CHANGEMENTS[changement.kind];
        return (
          <p key={rang} className="flex items-start gap-2.5">
            <Icone
              aria-hidden="true"
              strokeWidth={1.9}
              className="mt-0.5 size-4 shrink-0 text-texte-2"
            />
            <span>
              {phrase(changement)}{" "}
              <span className="text-texte-2">
                (le {formatDate(changement.date)})
              </span>
            </span>
          </p>
        );
      })}
      {mois.pays.map((paye, rang) => (
        <LignePaye key={rang} paye={paye} />
      ))}
    </li>
  );
}

/** Rien ne s'affiche à qui ne voit pas les salaires. */
export function HistoriqueDePaie({ employe }: { employe: string }) {
  const { peutTout, souscrit } = usePermissions();
  const [page, setPage] = React.useState(1);
  const lisible =
    peutTout(["payroll.read", "salary.read"]) && souscrit("payroll");
  const lecture = useLecture<PageApi<MoisDePaie>>(
    lisible ? `/payroll/employees/${employe}/history` : null,
    { parametres: { page, page_size: PAR_PAGE }, garderPrecedent: true },
  );
  if (!lisible) return null;
  const pages = Math.ceil((lecture.data?.total ?? 0) / PAR_PAGE);
  return (
    <SectionPage titre="Historique de paie">
      <EtatLecture
        lecture={lecture}
        titreErreur="L'historique de paie n'a pas pu être chargé."
        chargement={<SkeletonTable rows={3} columns={2} />}
        estVide={({ items }) => items.length === 0}
        vide={
          <p className="text-small text-texte-2">
            Ni contrat, ni paie pour l&apos;instant.
          </p>
        }
      >
        {({ items }) => (
          <ol className="flex flex-col">
            {items.map((mois) => (
              <Mois key={mois.month} mois={mois} />
            ))}
          </ol>
        )}
      </EtatLecture>
      {pages > 1 ? (
        <nav
          aria-label="Pagination de l'historique"
          className="flex items-center justify-end gap-3"
        >
          <span className="text-small text-texte-2 tabular">
            Page {page} sur {pages}
          </span>
          <Button
            variant="secondary"
            size="sm"
            disabled={page <= 1}
            onClick={() => setPage(page - 1)}
          >
            Plus récents
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={page >= pages}
            onClick={() => setPage(page + 1)}
          >
            Plus anciens
          </Button>
        </nav>
      ) : null}
    </SectionPage>
  );
}
