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
import { useEcriture } from "@/lib/api/requetes";
import { MentionReserve } from "./mention-reserve";
import type { DocumentRecu, EtatAnalyse } from "./types";
import { VisionneuseDocument, telechargerDocument } from "./visionneuse";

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

/** Titre, cadenas et nom de fichier ; un document disponible s'ouvre au clic. */
export function TitreDocument({ document: courant }: { document: DocumentRecu }) {
  const [ouvert, setOuvert] = React.useState(false);
  return (
    <span className="flex flex-col items-start">
      <span className="flex flex-wrap items-center gap-x-2">
        {courant.can_download ? (
          <button
            type="button"
            aria-label={`Ouvrir ${courant.title}`}
            onClick={() => setOuvert(true)}
            className="text-left font-medium text-action hover:underline"
          >
            {courant.title}
          </button>
        ) : (
          <span className="font-medium">{courant.title}</span>
        )}
        <MentionReserve document={courant} />
      </span>
      <span className="text-caption font-normal break-all text-texte-3">
        {courant.original_filename}
      </span>
      {ouvert ? (
        <VisionneuseDocument
          document={courant}
          surFermeture={() => setOuvert(false)}
        />
      ) : null}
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
        description={`« ${courant.title} » ne sera plus consultable. Son fichier s'efface ensuite du stockage, trente jours plus tard au plus tôt. La suppression est inscrite au journal d'audit.`}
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
