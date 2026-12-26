"use client";

/** Reçu imprimable (US-13-05) : le document vient toujours de l'API. */

import Link from "next/link";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { EtiquettePaiement } from "@/features/cash/affichage";
import type { Recu } from "@/features/cash/types";

export function EcranRecu({ id }: { id: string }) {
  const lecture = useLecture<Recu>(`/finance/receipts/${id}`);
  return (
    <CorpsPage largeur="fiche">
      <EtatLecture lecture={lecture} titreErreur="Le reçu n'a pas pu être chargé.">
        {(recu) => (
          <>
            <EntetePage
              titre={`Reçu ${recu.number}`}
              precision={formatMontant(recu.snapshot.amount_minor, recu.snapshot.currency)}
              avant={
                <Initiales nom={recu.snapshot.student.display_name} taille="lg" />
              }
              parent={{ href: "/finances/paiements", libelle: "Paiements" }}
              contexte={[
                recu.snapshot.student.display_name,
                formatDate(recu.issued_at),
                <EtiquettePaiement key="statut" statut={recu.status} />,
              ]}
              actions={
                <Button asChild variant="secondary">
                  <Link href={`/finances/paiements/${recu.payment_id}`}>
                    Voir le paiement
                  </Link>
                </Button>
              }
            />
            <ApercuDocument
              chemin={`/finance/receipts/${id}/pdf`}
              titre={`Reçu ${recu.number}`}
              nomFichier={`recu-${recu.number}.pdf`}
            />
          </>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
