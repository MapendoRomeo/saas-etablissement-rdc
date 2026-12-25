"use client";

import * as React from "react";
import { Download, Printer } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { chargerFichier, type EchecApi } from "@/lib/api/client";
import { cn } from "@/lib/utils";

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; url: string; nom: string }
  | { phase: "echec"; echec: EchecApi };

export type ApercuDocumentProps = {
  /** Chemin d'API du PDF, ex. `/report-cards/123/pdf`. */
  chemin: string;
  /** Nomme le document, ex. « Bulletin de KABEYA Ruth ». */
  titre: string;
  /** Employé si l'API n'annonce pas de nom de fichier. */
  nomFichier: string;
  className?: string;
};

/**
 * Aperçu du PDF réel, avec téléchargement et impression. Le fichier est lu par
 * le relais, donc avec la session, puis affiché depuis la mémoire.
 */
export function ApercuDocument({
  chemin,
  titre,
  nomFichier,
  className,
}: ApercuDocumentProps) {
  const cadre = React.useRef<HTMLIFrameElement>(null);
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [essai, setEssai] = React.useState(0);

  React.useEffect(() => {
    const annulation = new AbortController();
    let url: string | null = null;
    void chargerFichier(chemin, { signal: annulation.signal }).then(
      (resultat) => {
        if (annulation.signal.aborted) return;
        if (!resultat.ok) {
          setEtat({ phase: "echec", echec: resultat });
          return;
        }
        url = URL.createObjectURL(resultat.donnees.blob);
        setEtat({
          phase: "pret",
          url,
          nom: resultat.donnees.nom ?? nomFichier,
        });
      },
    );
    return () => {
      annulation.abort();
      if (url) URL.revokeObjectURL(url);
    };
  }, [chemin, nomFichier, essai]);

  if (etat.phase === "echec") {
    return (
      <ErrorState
        title="Le document n'a pas pu être ouvert."
        description={etat.echec.message}
        requestId={etat.echec.requestId}
        onRetry={() => {
          setEtat({ phase: "chargement" });
          setEssai((n) => n + 1);
        }}
        className={className}
      />
    );
  }

  const pret = etat.phase === "pret";
  return (
    <div className={cn("flex flex-col gap-3", className)}>
      <div className="flex flex-wrap gap-2">
        {pret ? (
          <Button asChild variant="secondary">
            <a href={etat.url} download={etat.nom}>
              <Download aria-hidden="true" className="size-4.5" />
              Télécharger
            </a>
          </Button>
        ) : (
          <Button variant="secondary" disabled>
            <Download aria-hidden="true" className="size-4.5" />
            Télécharger
          </Button>
        )}
        <Button
          variant="secondary"
          disabled={!pret}
          onClick={() => {
            cadre.current?.contentWindow?.focus();
            cadre.current?.contentWindow?.print();
          }}
          // Les téléphones n'affichent pas toujours un PDF intégré. Un ordinateur
          // agrandi à 200 %, aussi étroit qu'eux, garde le bouton.
          className="max-md:pointer-coarse:hidden"
        >
          <Printer aria-hidden="true" className="size-4.5" />
          Imprimer
        </Button>
      </div>
      {pret ? (
        // La feuille reste blanche en mode sombre : c'est l'image fidèle du
        // document imprimé.
        <iframe
          ref={cadre}
          src={etat.url}
          title={titre}
          className="h-[75dvh] w-full rounded-lg bg-papier ring-1 ring-separateur"
        />
      ) : (
        <div
          role="status"
          aria-busy="true"
          className="differe flex h-[75dvh] w-full items-center justify-center rounded-lg bg-structure text-small text-texte-2"
        >
          Ouverture du document…
        </div>
      )}
    </div>
  );
}

/** Imprime la page courante, sans la coque (règles `@media print`). */
export function BoutonImprimer({ libelle = "Imprimer" }: { libelle?: string }) {
  return (
    <Button
      variant="secondary"
      className="sans-impression"
      onClick={() => window.print()}
    >
      <Printer aria-hidden="true" className="size-4.5" />
      {libelle}
    </Button>
  );
}
