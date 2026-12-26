"use client";

/** Télécharge une facture ou un reçu d'abonnement (UX-TNT-10), et dit s'il n'a pas pu l'être. */

import * as React from "react";
import { Download } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { telecharger, type EchecApi } from "@/lib/api/client";

export function BoutonPdf({
  chemin,
  nomFichier,
  libelle,
  compact = false,
}: {
  /** Ex. `/subscriptions/invoices/<id>/pdf`. */
  chemin: string;
  /** Employé si l'API n'annonce pas de nom de fichier. */
  nomFichier: string;
  libelle: string;
  /** Icône seule, au bout d'une ligne ; le libellé reste lu. */
  compact?: boolean;
}) {
  const [enCours, setEnCours] = React.useState(false);
  const [echec, setEchec] = React.useState<EchecApi | null>(null);
  async function charger() {
    setEnCours(true);
    setEchec(null);
    const resultat = await telecharger(chemin, nomFichier);
    setEnCours(false);
    if (!resultat.ok) setEchec(resultat);
  }
  const icone = <Download aria-hidden="true" className="size-4.5" />;
  return (
    <div className="flex flex-col items-start gap-2">
      {compact ? (
        <Button
          variant="ghost"
          size="icone"
          aria-label={libelle}
          disabled={enCours}
          onClick={() => void charger()}
        >
          {icone}
        </Button>
      ) : (
        <Button
          variant="secondary"
          loading={enCours}
          loadingText="Préparation…"
          onClick={() => void charger()}
        >
          {icone}
          {libelle}
        </Button>
      )}
      {echec ? (
        <AlerteErreur titre={echec.message} requestId={echec.requestId} />
      ) : null}
    </div>
  );
}
