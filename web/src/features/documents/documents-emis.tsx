"use client";

import * as React from "react";
import { FileCheck2 } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import type { Paiement } from "@/features/cash/types";
import type { MaFiche } from "@/features/paie/types";
import type { Bulletin } from "@/features/reportcard/types";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";

type Emis = {
  id: string;
  titre: string;
  detail: string;
  date: string;
  chemin: string;
  nomFichier: string;
};

/** Au-delà, un dossier de plusieurs années pousserait le reste hors de l'écran. */
const MONTRES = 5;

/** Le bulletin que lit la famille, même si un avenant se prépare. */
function deBulletin(bulletin: Bulletin): Emis | null {
  if (!bulletin.published_id) return null;
  return {
    id: bulletin.published_id,
    titre: `Bulletin, ${bulletin.period?.name ?? "année entière"}`,
    detail: `${bulletin.class.display_name} · ${bulletin.year.name}`,
    date: bulletin.published_at ?? bulletin.generated_at,
    chemin: `/report-cards/${bulletin.published_id}/pdf`,
    nomFichier: `bulletin-${bulletin.number}.pdf`,
  };
}

function dePaiement(paiement: Paiement): Emis | null {
  if (!paiement.receipt) return null;
  const { id, number } = paiement.receipt;
  return {
    id,
    titre: `Reçu ${number}`,
    detail: [
      formatMontant(paiement.amount_minor, paiement.currency),
      paiement.status === "reversed" ? "paiement annulé" : null,
    ]
      .filter(Boolean)
      .join(" · "),
    date: paiement.paid_at,
    chemin: `/finance/receipts/${id}/pdf`,
    nomFichier: `recu-${number}.pdf`,
  };
}

function deFiche(fiche: MaFiche): Emis {
  return {
    id: fiche.id,
    titre: `Fiche de paie, ${fiche.period_label}`,
    detail: [
      `${formatMontant(fiche.net_minor, fiche.currency)} net`,
      fiche.correction ? "correctif" : null,
      fiche.payment_status === "cancelled" ? "paie annulée" : null,
    ]
      .filter(Boolean)
      .join(" · "),
    date: fiche.generated_at,
    chemin: `/payroll/payslips/${fiche.id}/pdf`,
    nomFichier: `${fiche.number}.pdf`,
  };
}

/** L'API rend cent éléments au plus : ce qui dépasse se dit. */
const auDela = ({ data }: { data?: PageApi<unknown> }) =>
  Math.max(0, (data?.total ?? 0) - (data?.items.length ?? 0));

/**
 * Ce que l'école a déjà émis pour une personne (FR-DOC-005) : retrouvé dans son
 * dossier sans y être recopié. Rien ne s'affiche si la personne n'a aucun droit sur
 * ces documents, ou s'il n'y en a aucun.
 */
function ListeEmis({
  emis,
  echec,
  caches,
}: {
  emis: Emis[];
  echec: { message: string } | null;
  /** Documents plus anciens que l'API n'a pas rendus. */
  caches: number;
}) {
  const [ouvert, setOuvert] = React.useState<Emis | null>(null);
  const [tout, setTout] = React.useState(false);
  if (emis.length === 0 && !echec) return null;
  const tries = emis.toSorted((a, b) => b.date.localeCompare(a.date));
  const montres = tout ? tries : tries.slice(0, MONTRES);

  return (
    <SectionPage titre="Émis par l'école">
      {echec ? (
        <Alerte ton="attention" titre="Cette liste est incomplète.">
          {echec.message}
        </Alerte>
      ) : null}
      <ListeGroupee
        titre="Émis par l'école"
        titreMasque
        aide={
          tout && caches > 0
            ? `Les ${tries.length} plus récents sur ${tries.length + caches}.`
            : undefined
        }
      >
        {montres.map((document) => (
          <LigneListe
            key={document.id}
            icone={FileCheck2}
            titre={
              <button
                type="button"
                aria-label={`Ouvrir ${document.titre}`}
                onClick={() => setOuvert(document)}
                className="text-left font-medium text-action hover:underline"
              >
                {document.titre}
              </button>
            }
            detail={`${document.detail} · ${formatDate(document.date)}`}
          />
        ))}
      </ListeGroupee>
      {montres.length < tries.length ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => setTout(true)}
        >
          Tout afficher ({tries.length + caches})
        </Button>
      ) : null}
      <Sheet
        open={ouvert !== null}
        onOpenChange={(ouverte) => {
          if (!ouverte) setOuvert(null);
        }}
      >
        {ouvert ? (
          <SheetContent
            titre={ouvert.titre}
            description={`${ouvert.detail} · ${formatDate(ouvert.date)}`}
            className="md:max-w-dialog-lg"
          >
            <ApercuDocument
              chemin={ouvert.chemin}
              titre={ouvert.titre}
              nomFichier={ouvert.nomFichier}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </SectionPage>
  );
}

/** Bulletins et reçus d'un élève ; chaque liste vient de son domaine, avec ses droits. */
export function EmisPourUnEleve({ id }: { id: string }) {
  const { peut, souscrit } = usePermissions();
  const bulletins = useLecture<{ items: Bulletin[] }>(
    peut("reportcard.read") && souscrit("assessment") ? "/report-cards" : null,
    { parametres: { student_id: id } },
  );
  const paiements = useLecture<PageApi<Paiement>>(
    peut("payment.read") && souscrit("finance") ? "/finance/payments" : null,
    { parametres: { student_id: id, page_size: 100 } },
  );
  return (
    <ListeEmis
      emis={[
        ...(bulletins.data?.items ?? []).map(deBulletin),
        ...(paiements.data?.items ?? []).map(dePaiement),
      ].filter((document) => document !== null)}
      echec={bulletins.error ?? paiements.error}
      caches={auDela(paiements)}
    />
  );
}

/** Fiches de paie d'un employé, pour qui voit les salaires. */
export function EmisPourUnEmploye({ id }: { id: string }) {
  const { peutTout, souscrit } = usePermissions();
  const fiches = useLecture<PageApi<MaFiche>>(
    peutTout(["payroll.read", "salary.read"]) && souscrit("payroll")
      ? `/payroll/employees/${id}/payslips`
      : null,
    { parametres: { page_size: 100 } },
  );
  return (
    <ListeEmis
      emis={(fiches.data?.items ?? []).map(deFiche)}
      echec={fiches.error}
      caches={auDela(fiches)}
    />
  );
}
