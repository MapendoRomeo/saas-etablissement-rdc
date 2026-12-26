"use client";

/** Justificatifs d'absence d'un enfant : en déposer un, suivre la réponse (UC-ATT-004). */

import * as React from "react";
import { CircleCheck, CircleX, Clock, Plus, type LucideIcon } from "lucide-react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { FormulaireJustificatif } from "@/features/attendance/justificatifs-depot";
import { JoindrePiece } from "@/features/attendance/justificatifs-piece";
import type { Justificatif, PageJustificatifs } from "@/features/attendance/types";
import {
  Ligne,
  SqueletteLignes,
  type TonLigne,
} from "@/features/famille/ligne";
import { FRAICHEUR, formatDateSimple } from "@/features/famille/textes";
import { useLecture } from "@/lib/api/requetes";

const ETATS: Record<
  Justificatif["status"],
  { libelle: string; ton: TonLigne; icone: LucideIcon }
> = {
  pending: { libelle: "En attente", ton: "alerte", icone: Clock },
  accepted: { libelle: "Accepté", ton: "succes", icone: CircleCheck },
  rejected: { libelle: "Refusé", ton: "danger", icone: CircleX },
};

function jours({ start_date, end_date }: Justificatif): string {
  return start_date === end_date
    ? formatDateSimple(start_date)
    : `Du ${formatDateSimple(start_date)} au ${formatDateSimple(end_date)}`;
}

export function JustificatifsDeLEnfant({
  eleveId,
  depose,
  jour,
}: {
  eleveId: string;
  /** Ce compte est celui d'un parent, non de l'élève. */
  depose: boolean;
  /** Dernière absence à justifier, proposée au dépôt. */
  jour?: string;
}) {
  const [depot, setDepot] = React.useState(false);
  const lecture = useLecture<PageJustificatifs>("/attendance/justifications", {
    parametres: { student_id: eleveId, page_size: 50 },
    fraicheur: FRAICHEUR,
  });
  const admises = lecture.data?.documents_available ?? false;
  return (
    <SectionPage
      titre="Justificatifs"
      className="max-w-texte"
      actions={
        depose && lecture.data ? (
          <Button size="lg" onClick={() => setDepot(true)}>
            <Plus aria-hidden="true" className="size-4.5" />
            Justifier une absence
          </Button>
        ) : null
      }
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les justificatifs n'ont pas pu être chargés."
        chargement={
          <SqueletteLignes lignes={2} libelle="Chargement des justificatifs…" />
        }
        estVide={({ items }) => items.length === 0}
        vide={
          <p className="text-body text-texte-2">
            {depose
              ? "Envoyez à l'école le motif d'une absence, avec le certificat ou le mot qui l'explique. Sa réponse s'affichera ici."
              : "Un parent peut envoyer un justificatif à l'école depuis son compte."}
          </p>
        }
      >
        {({ items, total }) => (
          <>
            <ul aria-label="Justificatifs envoyés">
              {items.map((ligne) => {
                const etat = ETATS[ligne.status];
                return (
                  <Ligne
                    key={ligne.id}
                    icone={etat.icone}
                    ton={etat.ton}
                    titre={jours(ligne)}
                    detail={[ligne.reason, ligne.document_name]
                      .filter(Boolean)
                      .join(" · ")}
                    valeur={etat.libelle}
                  >
                    {ligne.review_note ? (
                      <p className="mt-2 pl-14.5 text-body text-texte-1">
                        Réponse de l&apos;école : {ligne.review_note}
                      </p>
                    ) : null}
                    {/* Sa propre demande, que l'école n'a pas encore traitée. */}
                    {depose &&
                    admises &&
                    ligne.status === "pending" &&
                    ligne.submitted_by &&
                    !ligne.document_id ? (
                      <div className="mt-3">
                        <JoindrePiece justificatif={ligne} />
                      </div>
                    ) : null}
                  </Ligne>
                );
              })}
            </ul>
            {total > items.length ? (
              <p className="text-body text-texte-2">
                Les {items.length} plus récents, sur {total}.
              </p>
            ) : null}
          </>
        )}
      </EtatLecture>
      <Sheet open={depot} onOpenChange={setDepot}>
        <SheetContent
          titre="Justifier une absence"
          description="L'école lit votre justificatif, puis l'accepte ou le refuse."
        >
          <FormulaireJustificatif
            eleveId={eleveId}
            jour={jour}
            piecesAdmises={admises}
            aide="Lu par la direction et les surveillants, pas par les enseignants."
            libelle="Envoyer à l'école"
            succes="Justificatif envoyé. La réponse de l'école s'affichera ici."
            surFin={() => setDepot(false)}
          />
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
