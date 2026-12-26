"use client";

import * as React from "react";
import { toast } from "sonner";
import { Download } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  appelApi,
  type FichierApi,
  type ResultatApi,
} from "@/lib/api/client";
import { formatDate } from "@/lib/format";
import { MentionReserve } from "./mention-reserve";
import type { DocumentRecu } from "./types";

type Lien = { url: string; original_filename: string };

/** L'adresse signée expire en quelques minutes : demandée au clic, jamais gardée. */
const demanderLien = (id: string, signal?: AbortSignal) =>
  appelApi<Lien>("GET", `/documents/${id}/download`, { signal });

/** Télécharge un document ; rend le motif d'un échec. */
export async function telechargerDocument(
  document_: Pick<DocumentRecu, "id" | "original_filename">,
): Promise<string | null> {
  const reponse = await demanderLien(document_.id);
  if (!reponse.ok) return reponse.message;
  const lien = document.createElement("a");
  lien.href = reponse.donnees.url;
  lien.rel = "noopener noreferrer";
  // Le stockage impose le téléchargement et le nom du fichier.
  lien.download = document_.original_filename;
  document.body.append(lien);
  lien.click();
  lien.remove();
  return null;
}

/** Contenu d'un document déposé, lu dans le stockage par son adresse signée. */
async function lireDocument(
  id: string,
  { signal }: { signal: AbortSignal },
): Promise<ResultatApi<FichierApi>> {
  const lien = await demanderLien(id, signal);
  if (!lien.ok) return lien;
  try {
    // L'adresse porte la signature : ni session, ni page d'origine à transmettre.
    const reponse = await fetch(lien.donnees.url, {
      credentials: "omit",
      referrerPolicy: "no-referrer",
      signal,
    });
    if (reponse.ok) {
      return {
        ok: true,
        statut: reponse.status,
        donnees: {
          blob: await reponse.blob(),
          nom: lien.donnees.original_filename,
        },
      };
    }
  } catch {
    // Réseau coupé, ou stockage qui n'admet que le téléchargement.
  }
  return {
    ok: false,
    statut: 0,
    code: "PREVIEW_UNAVAILABLE",
    message: "L'aperçu n'a pas pu être chargé. Le document se télécharge.",
    details: [],
  };
}

/**
 * Un document déposé, dans la visionneuse du site : le voir, le télécharger et
 * l'imprimer sans quitter l'écran (UX-DOC-03).
 */
export function VisionneuseDocument({
  document: courant,
  surFermeture,
}: {
  document: DocumentRecu;
  surFermeture: () => void;
}) {
  return (
    <Sheet
      open
      onOpenChange={(ouverte) => {
        if (!ouverte) surFermeture();
      }}
    >
      <SheetContent
        titre={courant.title}
        description={[
          courant.category_label,
          courant.owner.label,
          formatDate(courant.created_at),
          formatTaille(courant.size_bytes),
        ]
          .filter(Boolean)
          .join(" · ")}
        className="md:max-w-dialog-lg"
      >
        <div className="flex flex-col gap-4">
          {courant.sensitive || courant.access_level === "restricted" ? (
            <Alerte titre={<MentionReserve document={courant} />}>
              Cette consultation est inscrite à votre nom au journal d&apos;audit.
            </Alerte>
          ) : null}
          <ApercuDocument
            chemin={courant.id}
            titre={courant.title}
            nomFichier={courant.original_filename}
            charger={lireDocument}
            recours={
              <Button
                variant="secondary"
                onClick={() =>
                  void telechargerDocument(courant).then((echec) => {
                    if (echec) toast.error(echec);
                  })
                }
              >
                <Download aria-hidden="true" className="size-4.5" />
                Télécharger
              </Button>
            }
          />
        </div>
      </SheetContent>
    </Sheet>
  );
}
