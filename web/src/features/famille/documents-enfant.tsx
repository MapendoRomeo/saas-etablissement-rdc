"use client";

/** Documents que l'école partage avec la famille (UX-PAR-06, US-21-09). */

import * as React from "react";
import Link from "next/link";
import { Eye, FileText } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { MentionReserve } from "@/features/documents/mention-reserve";
import type { DocumentRecu } from "@/features/documents/types";
import { VisionneuseDocument } from "@/features/documents/visionneuse";
import { Ligne, SqueletteLignes } from "@/features/famille/ligne";
import { FRAICHEUR } from "@/features/famille/textes";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatLongDate } from "@/lib/format";

export function DocumentsDeLEnfant({ eleveId }: { eleveId: string }) {
  const [ouvert, setOuvert] = React.useState<DocumentRecu | null>(null);
  const documents = useLecture<PageApi<DocumentRecu>>("/documents", {
    parametres: { owner_type: "student", owner_id: eleveId, page_size: 100 },
    fraicheur: FRAICHEUR,
  });
  // Un membre du personnel qui est aussi parent verrait ici, par son rôle, des
  // documents internes : cet écran ne montre que ceux destinés aux familles.
  const partages = (page: PageApi<DocumentRecu>) =>
    page.items.filter((document) => document.access_level === "family");
  return (
    <EtatLecture
      lecture={documents}
      titreErreur="Les documents n'ont pas pu être chargés."
      chargement={
        <SqueletteLignes lignes={3} libelle="Chargement des documents…" />
      }
      estVide={(page) => partages(page).length === 0}
      vide={
        <EmptyState
          icon={FileText}
          title="Aucun document partagé."
          description="Les attestations et courriers que l'école vous adresse apparaîtront ici."
        />
      }
    >
      {(page) => (
        <div className="flex max-w-texte flex-col gap-3">
          <ul aria-label="Documents partagés">
            {partages(page).map((document) => (
              <Ligne
                key={document.id}
                icone={FileText}
                titre={
                  <span className="flex flex-wrap items-center gap-x-2">
                    {document.title}
                    <MentionReserve document={document} />
                  </span>
                }
                detail={[
                  document.category_label,
                  // Partagé avec toute la classe, et non pour cet enfant seul.
                  document.owner.type === "class" ? document.owner.label : null,
                  formatLongDate(document.created_at),
                  formatTaille(document.size_bytes),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              >
                <div className="mt-3 pl-14.5">
                  {document.can_download ? (
                    <Button
                      variant="secondary"
                      size="lg"
                      aria-label={`Ouvrir le document ${document.title}`}
                      onClick={() => setOuvert(document)}
                    >
                      <Eye aria-hidden="true" className="size-4.5" />
                      Ouvrir
                    </Button>
                  ) : (
                    <p className="text-small text-texte-2">
                      Ouverture momentanément indisponible.
                    </p>
                  )}
                </div>
              </Ligne>
            ))}
          </ul>
          {page.total > page.items.length ? (
            <p className="text-small text-texte-2">
              Les plus récents sont affichés.{" "}
              <Link
                href="/documents"
                className="font-medium text-action hover:underline"
              >
                Voir tous les documents
              </Link>
            </p>
          ) : null}
          {ouvert ? (
            <VisionneuseDocument
              document={ouvert}
              surFermeture={() => setOuvert(null)}
            />
          ) : null}
        </div>
      )}
    </EtatLecture>
  );
}
