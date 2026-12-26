"use client";

import * as React from "react";
import { Download, Printer } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import {
  chargerFichier,
  type EchecApi,
  type FichierApi,
  type ResultatApi,
} from "@/lib/api/client";
import { cn } from "@/lib/utils";

/**
 * Ce qui s'affiche, reconnu à ses premiers octets. Le type annoncé ne compte pas :
 * une page déguisée en PDF s'exécuterait dans le site, avec la session.
 */
const AFFICHABLES: readonly { type: string; debut: readonly number[] }[] = [
  { type: "application/pdf", debut: [0x25, 0x50, 0x44, 0x46, 0x2d] },
  { type: "image/jpeg", debut: [0xff, 0xd8, 0xff] },
  { type: "image/png", debut: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] },
];

/** Le même contenu sous son vrai type ; `null` s'il ne doit pas s'afficher. */
async function enAffichable(blob: Blob): Promise<Blob | null> {
  const octets = new Uint8Array(await blob.slice(0, 8).arrayBuffer());
  const reconnu = AFFICHABLES.find(({ debut }) =>
    debut.every((octet, rang) => octets[rang] === octet),
  );
  return reconnu ? blob.slice(0, blob.size, reconnu.type) : null;
}

const NON_AFFICHABLE: EchecApi = {
  ok: false,
  statut: 0,
  code: "NOT_DISPLAYABLE",
  message: "Seuls un PDF ou une image s'affichent ici.",
  details: [],
};

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; url: string; nom: string; image: boolean }
  | { phase: "echec"; echec: EchecApi };

export type ApercuDocumentProps = {
  /** Chemin d'API du document, ex. `/report-cards/123/pdf`. */
  chemin: string;
  /** Nomme le document, ex. « Bulletin de KABEYA Ruth ». */
  titre: string;
  /** Employé si l'API n'annonce pas de nom de fichier. */
  nomFichier: string;
  /**
   * Lit le fichier autrement que par le relais : un document déposé vient du
   * stockage. Fonction stable, déclarée hors du composant.
   */
  charger?: (
    chemin: string,
    options: { signal: AbortSignal },
  ) => Promise<ResultatApi<FichierApi>>;
  /** Recours proposé sous l'erreur quand le document ne s'ouvre pas. */
  recours?: React.ReactNode;
  className?: string;
};

/** Une image n'a pas de lecteur qui imprime : un cadre caché la met à la page. */
function imprimerImage(url: string) {
  const cadre = document.createElement("iframe");
  cadre.setAttribute("aria-hidden", "true");
  cadre.tabIndex = -1;
  cadre.style.cssText = "position:fixed;width:0;height:0;border:0";
  cadre.srcdoc = `<style>@page{margin:12mm}body{margin:0}img{display:block;max-width:100%;max-height:100vh;margin:auto}</style><img src="${url}" alt="">`;
  cadre.onload = () => {
    const page = cadre.contentWindow;
    page?.addEventListener("afterprint", () => cadre.remove());
    page?.focus();
    page?.print();
  };
  document.body.append(cadre);
}

/**
 * Aperçu du document réel, PDF ou image, avec téléchargement et impression. Le
 * fichier est lu avec la session, puis affiché depuis la mémoire.
 */
export function ApercuDocument({
  chemin,
  titre,
  nomFichier,
  charger = chargerFichier,
  recours,
  className,
}: ApercuDocumentProps) {
  const cadre = React.useRef<HTMLIFrameElement>(null);
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [essai, setEssai] = React.useState(0);

  React.useEffect(() => {
    const annulation = new AbortController();
    let url: string | null = null;
    async function ouvrir() {
      const resultat = await charger(chemin, { signal: annulation.signal });
      const blob = resultat.ok ? await enAffichable(resultat.donnees.blob) : null;
      if (annulation.signal.aborted) return;
      if (!resultat.ok || !blob) {
        setEtat({
          phase: "echec",
          echec: resultat.ok ? NON_AFFICHABLE : resultat,
        });
        return;
      }
      url = URL.createObjectURL(blob);
      setEtat({
        phase: "pret",
        url,
        nom: resultat.donnees.nom ?? nomFichier,
        image: blob.type.startsWith("image/"),
      });
    }
    void ouvrir();
    return () => {
      annulation.abort();
      if (url) URL.revokeObjectURL(url);
    };
  }, [charger, chemin, nomFichier, essai]);

  if (etat.phase === "echec") {
    return (
      <div className={cn("flex flex-col items-start gap-3", className)}>
        <ErrorState
          title="Le document n'a pas pu être ouvert."
          description={etat.echec.message}
          requestId={etat.echec.requestId}
          onRetry={() => {
            setEtat({ phase: "chargement" });
            setEssai((n) => n + 1);
          }}
          className="w-full"
        />
        {recours}
      </div>
    );
  }

  const pret = etat.phase === "pret";
  const image = pret && etat.image;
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
            if (pret && etat.image) {
              imprimerImage(etat.url);
              return;
            }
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
      {image ? (
        // eslint-disable-next-line @next/next/no-img-element -- lue en mémoire
        <img
          src={etat.url}
          alt={titre}
          className="max-h-[75dvh] w-full rounded-lg bg-papier object-contain ring-1 ring-separateur"
        />
      ) : pret ? (
        <>
          {/* Au-dessus du cadre : dessous, un cadre resté vide la pousserait hors
              de l'écran. */}
          <p className="hidden text-caption text-texte-2 max-md:pointer-coarse:block">
            Rien ne s&apos;affiche ? Votre téléphone n&apos;ouvre pas ce document
            ici : téléchargez-le.
          </p>
          {/* La feuille reste blanche en mode sombre : c'est l'image fidèle du
              document imprimé. */}
          <iframe
            ref={cadre}
            src={etat.url}
            title={titre}
            className="h-[75dvh] w-full rounded-lg bg-papier ring-1 ring-separateur"
          />
        </>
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
