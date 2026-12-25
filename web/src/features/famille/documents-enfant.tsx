"use client";

/** Documents que l'école partage avec la famille (UX-PAR-06, US-21-09). */

import { FileText } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { BoutonFichier } from "@/features/famille/bouton-fichier";
import { Ligne, SqueletteLignes } from "@/features/famille/ligne";
import { FRAICHEUR } from "@/features/famille/textes";
import type { DocumentFamille } from "@/features/famille/types";
import { appelApi } from "@/lib/api/client";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDecimal, formatLongDate } from "@/lib/format";

function taille(octets: number): string {
  return octets < 1_000_000
    ? `${Math.max(1, Math.round(octets / 1000))}\u00a0ko`
    : `${formatDecimal(octets / 1_000_000, 1)}\u00a0Mo`;
}

/** Le fichier vient du stockage par une adresse signée de courte durée. */
async function ouvrirDocument(id: string) {
  const resultat = await appelApi<{ url: string }>(
    "GET",
    `/documents/${id}/download`,
  );
  if (resultat.ok) window.location.assign(resultat.donnees.url);
  return resultat;
}

export function DocumentsDeLEnfant({ eleveId }: { eleveId: string }) {
  const documents = useLecture<PageApi<DocumentFamille>>("/documents", {
    parametres: { owner_type: "student", owner_id: eleveId, page_size: 100 },
    fraicheur: FRAICHEUR,
  });
  // Un membre du personnel qui est aussi parent verrait ici, par son rôle, des
  // documents internes : cet écran ne montre que ceux destinés aux familles.
  const partages = (page: PageApi<DocumentFamille>) =>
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
        <ul aria-label="Documents partagés" className="max-w-texte">
          {partages(page).map((document) => (
            <Ligne
              key={document.id}
              icone={FileText}
              titre={document.title}
              detail={`${document.category_label} · ${formatLongDate(document.created_at)} · ${taille(document.size_bytes)}`}
            >
              <div className="mt-3 pl-14.5">
                {document.can_download ? (
                  <BoutonFichier
                    libelle="Ouvrir"
                    description={`Ouvrir le document ${document.title}`}
                    ouvrir={() => ouvrirDocument(document.id)}
                  />
                ) : (
                  <p className="text-small text-texte-2">
                    Téléchargement momentanément indisponible.
                  </p>
                )}
              </div>
            </Ligne>
          ))}
        </ul>
      )}
    </EtatLecture>
  );
}
