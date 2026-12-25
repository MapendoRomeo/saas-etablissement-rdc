"use client";

import * as React from "react";
import { toast } from "sonner";
import {
  CircleAlert,
  Clock,
  Download,
  RotateCw,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut } from "@/components/patterns/status-badge";
import { appelApi } from "@/lib/api/client";
import { useEcriture } from "@/lib/api/requetes";
import type { DocumentRecu, EtatAnalyse } from "./types";

/**
 * Télécharge un document par son URL signée, demandée au moment du clic : elle
 * expire en quelques minutes et n'est jamais gardée.
 */
export async function telechargerDocument(
  document_: DocumentRecu,
): Promise<string | null> {
  const reponse = await appelApi<{ url: string }>(
    "GET",
    `/documents/${document_.id}/download`,
  );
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

const ETATS: Record<
  EtatAnalyse,
  Pick<React.ComponentProps<typeof Statut>, "ton" | "icone"> & {
    libelle: string;
  }
> = {
  clean: { libelle: "Disponible" },
  awaiting_upload: { libelle: "Envoi non terminé", ton: "warning", icone: Clock },
  pending: { libelle: "Analyse en cours", ton: "info", icone: Clock },
  unavailable: { libelle: "Analyse en attente", ton: "warning", icone: Clock },
  failed: { libelle: "Analyse échouée", ton: "warning", icone: CircleAlert },
  infected: { libelle: "Bloqué", ton: "danger", icone: ShieldAlert },
  rejected: { libelle: "Refusé", ton: "danger", icone: CircleAlert },
};

/** Statut d'un document ; le motif n'accompagne que les états anormaux. */
export function StatutDocument({
  document: courant,
  avecMotif = false,
}: {
  document: DocumentRecu;
  avecMotif?: boolean;
}) {
  const { libelle, ...apparence } = ETATS[courant.scan.state];
  const motif = avecMotif && courant.scan.state !== "clean";
  return (
    <span className="flex flex-col gap-0.5">
      <Statut {...apparence}>{libelle}</Statut>
      {motif ? (
        <span className="text-caption text-texte-2">
          {courant.scan.message}
        </span>
      ) : null}
    </span>
  );
}

/** Titre et nom de fichier ; un document disponible se télécharge au clic. */
export function TitreDocument({ document: courant }: { document: DocumentRecu }) {
  const [enCours, setEnCours] = React.useState(false);
  const nom = (
    <span className="text-caption font-normal text-texte-3">
      {courant.original_filename}
    </span>
  );
  if (!courant.can_download) {
    return (
      <span className="flex flex-col">
        <span className="font-medium">{courant.title}</span>
        {nom}
      </span>
    );
  }
  return (
    <span className="flex flex-col items-start">
      <button
        type="button"
        disabled={enCours}
        aria-label={`Télécharger ${courant.title}`}
        onClick={async () => {
          setEnCours(true);
          const echec = await telechargerDocument(courant);
          setEnCours(false);
          if (echec) toast.error(echec);
        }}
        className="text-left font-medium text-action hover:underline disabled:text-texte-3"
      >
        {courant.title}
      </button>
      {nom}
    </span>
  );
}

/** Menu d'un document : seules les actions permises par l'API y figurent. */
export function ActionsDocument({
  document: courant,
}: {
  document: DocumentRecu;
}) {
  const [aSupprimer, setASupprimer] = React.useState(false);
  const supprimer = useEcriture<void>({
    methode: "DELETE",
    chemin: `/documents/${courant.id}`,
    corps: () => undefined,
    invalide: ["/documents"],
    succes: "Document supprimé.",
    apresSucces: () => setASupprimer(false),
  });
  const relancer = useEcriture<void>({
    chemin: `/documents/${courant.id}/scan`,
    corps: () => undefined,
    invalide: ["/documents"],
    succes: "Analyse relancée.",
  });

  return (
    <>
      <MenuActions
        libelle={`Actions pour ${courant.title}`}
        actions={[
          courant.can_download && {
            libelle: "Télécharger",
            icone: Download,
            surChoix: () =>
              void telechargerDocument(courant).then((echec) => {
                if (echec) toast.error(echec);
              }),
          },
          courant.can_rescan && {
            libelle: "Relancer l'analyse",
            icone: RotateCw,
            surChoix: () =>
              relancer.mutate(undefined, {
                onError: (erreur) => toast.error(erreur.message),
              }),
          },
          courant.can_delete && {
            libelle: "Supprimer",
            icone: Trash2,
            destructive: true,
            surChoix: () => setASupprimer(true),
          },
        ]}
      />
      <ConfirmDialog
        open={aSupprimer}
        onOpenChange={(ouvert) => {
          setASupprimer(ouvert);
          if (!ouvert) supprimer.reset();
        }}
        title="Supprimer ce document ?"
        description={`« ${courant.title} » ne sera plus consultable. La suppression est inscrite au journal d'audit.`}
        confirmLabel="Supprimer le document"
        variant="destructive"
        loading={supprimer.isPending}
        loadingLabel="Suppression…"
        error={supprimer.error?.message}
        onConfirm={() => supprimer.mutate()}
      />
    </>
  );
}
