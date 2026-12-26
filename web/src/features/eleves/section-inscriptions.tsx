"use client";

import { Archive, CircleCheck, Clock, LogOut } from "lucide-react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { LIBELLES_STATUT_INSCRIPTION } from "@/features/eleves/libelles";
import type {
  Eleve,
  FraisApplicable,
  StatutInscription,
} from "@/features/eleves/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

export function StatutDeLInscription({ statut }: { statut: StatutInscription }) {
  const libelle = LIBELLES_STATUT_INSCRIPTION[statut];
  if (statut === "transferred" || statut === "withdrawn") {
    return (
      <Statut ton="neutral" icone={LogOut}>
        {libelle}
      </Statut>
    );
  }
  if (statut === "draft") {
    return (
      <Statut ton="info" icone={Clock}>
        {libelle}
      </Statut>
    );
  }
  if (statut === "archived") {
    return (
      <Statut ton="neutral" icone={Archive}>
        {libelle}
      </Statut>
    );
  }
  if (statut === "completed") {
    return (
      <Statut ton="success" icone={CircleCheck}>
        {libelle}
      </Statut>
    );
  }
  return <Statut>{libelle}</Statut>;
}

/** L'élève n'est pas entré dans la classe : à confirmer, ou abandonnée. */
const PREINSCRIPTIONS: readonly StatutInscription[] = ["draft", "archived"];

/** Parcours de l'élève : chaque année, et chaque classe avec ses dates. */
export function SectionInscriptions({ eleve }: { eleve: Eleve }) {
  if (eleve.enrollments.length === 0) {
    return (
      <SectionPage titre="Inscriptions">
        <p className="text-small text-texte-2">
          Cet élève n&apos;a jamais été inscrit dans une classe.
        </p>
      </SectionPage>
    );
  }
  return (
    <SectionPage titre="Inscriptions">
      {/* Le parcours se lit comme une ligne : plein pour l'inscription en
          cours, évidé pour celles qui sont closes. */}
      <ol className="flex flex-col pt-1">
        {eleve.enrollments.map((inscription) => (
          <li
            key={inscription.id}
            className="relative flex flex-col gap-1.5 pb-6 pl-7 text-small not-last:before:absolute not-last:before:top-5 not-last:before:bottom-0 not-last:before:left-1.5 not-last:before:w-0.5 not-last:before:rounded-full not-last:before:bg-separateur last:pb-0"
          >
            <span
              aria-hidden="true"
              className={cn(
                "absolute top-1 left-0 size-3.5 rounded-full border-3 border-encre-ciel",
                inscription.status === "active" && "bg-encre-ciel",
              )}
            />
            <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
              <p className="text-headline font-semibold">
                {inscription.academic_year.name} ·{" "}
                {inscription.class.display_name}
              </p>
              <StatutDeLInscription statut={inscription.status} />
            </div>
            <p className="text-texte-2">
              {PREINSCRIPTIONS.includes(inscription.status)
                ? "Préinscrit"
                : "Inscrit"}{" "}
              le {formatDate(inscription.enrollment_date)}, n°{" "}
              <span className="tabular">{inscription.number}</span>
              {inscription.exit_date
                ? `, ${
                    inscription.status === "archived" ? "abandonnée" : "sorti"
                  } le ${formatDate(inscription.exit_date)}`
                : ""}
              {inscription.exit_reason ? ` : ${inscription.exit_reason}` : ""}
            </p>
            {inscription.class_history.length > 1 ? (
              <ul className="flex flex-col gap-1 text-texte-2">
                {inscription.class_history.map((etape) => (
                  <li key={`${etape.class.id}-${etape.start_date}`}>
                    {etape.class.display_name},{" "}
                    {etape.end_date
                      ? `du ${formatDate(etape.start_date)} au ${formatDate(etape.end_date)}`
                      : `depuis le ${formatDate(etape.start_date)}`}
                    {etape.reason ? ` : ${etape.reason}` : ""}
                    {etape.reason && etape.changed_by?.label
                      ? ` (${etape.changed_by.label})`
                      : ""}
                  </li>
                ))}
              </ul>
            ) : null}
          </li>
        ))}
      </ol>
    </SectionPage>
  );
}

/** Frais de la grille qui concernent l'élève ; la finance établit la facture. */
export function SectionFraisApplicables({ eleve }: { eleve: Eleve }) {
  const { peutTout } = usePermissions();
  const inscription = eleve.current_enrollment;
  const visible = peutTout(["fee.read", "enrollment.read"]);
  const lecture = useLecture<{ items: FraisApplicable[] }>(
    visible && inscription ? `/enrollments/${inscription.id}/fees` : null,
  );
  if (!visible || !inscription) return null;
  return (
    <SectionPage
      titre="Frais applicables"
      aide={`Selon la grille ${inscription.academic_year.name}.`}
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les frais n'ont pas pu être chargés."
        estVide={(frais) => frais.items.length === 0}
        vide={
          <p className="text-small text-texte-2">
            La grille des frais ne prévoit rien pour cette classe.
          </p>
        }
      >
        {(frais) => (
          <Tableau
            legende="Frais applicables à cette inscription"
            dense
            cle={(ligne) => ligne.id}
            lignes={frais.items}
            colonnes={[
              { cle: "name", titre: "Frais", rendu: (f) => f.name },
              {
                cle: "mandatory",
                titre: "Caractère",
                rendu: (f) => (f.mandatory ? "Obligatoire" : "Facultatif"),
              },
              {
                cle: "amount",
                titre: "Montant",
                alignement: "droite",
                mobile: "valeur",
                rendu: (f) =>
                  formatMontant(f.amount.amount_minor, f.amount.currency),
              },
            ]}
          />
        )}
      </EtatLecture>
    </SectionPage>
  );
}
