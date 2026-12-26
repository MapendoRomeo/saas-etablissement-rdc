"use client";

/** Pièce d'un justificatif d'absence : l'envoyer, puis la lire (FR-ATT-005). */

import * as React from "react";
import { Eye, FileText } from "lucide-react";
import { toast } from "sonner";
import {
  Televersement,
  envoyerFichier,
} from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import type { Justificatif } from "@/features/attendance/types";
import type { DocumentRecu } from "@/features/documents/types";
import { VisionneuseDocument } from "@/features/documents/visionneuse";
import { appelApi } from "@/lib/api/client";
import { useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

/** Ce que le serveur admet, vérifié aussi avant l'envoi. */
export const FICHIERS_ADMIS = {
  types: ["application/pdf", "image/jpeg", "image/png"],
  formats: "PDF, JPEG ou PNG",
  tailleMax: 20 * 1024 * 1024,
};

type Reserve = {
  document: { id: string };
  upload: { url: string; headers: Record<string, string> };
};
export type EnvoiPiece =
  | { ok: true; justificatif: Justificatif }
  | { ok: false; motif: string };

/** Réserve une adresse, y envoie le fichier, puis fait contrôler ce qui est arrivé. */
export async function envoyerPiece(
  id: string,
  fichier: File,
  options: { surProgression: (part: number) => void; signal: AbortSignal },
): Promise<EnvoiPiece> {
  const chemin = `/attendance/justifications/${id}/document`;
  const reserve = await appelApi<Reserve>("POST", chemin, {
    corps: {
      original_filename: fichier.name,
      mime_type: fichier.type,
      size_bytes: fichier.size,
    },
  });
  if (!reserve.ok) return { ok: false, motif: reserve.message };
  const { document: piece, upload } = reserve.donnees;
  const envoye = await envoyerFichier(upload.url, fichier, {
    ...options,
    entetes: upload.headers,
  });
  if (!envoye) {
    return {
      ok: false,
      motif:
        "L'envoi du fichier a été interrompu. Vérifiez votre connexion, puis recommencez.",
    };
  }
  const recue = await appelApi<Justificatif>(
    "POST",
    `${chemin}/${piece.id}/complete`,
  );
  return recue.ok
    ? { ok: true, justificatif: recue.donnees }
    : { ok: false, motif: recue.message };
}

/** Part envoyée, de 0 à 1, et de quoi interrompre l'envoi si l'écran se ferme. */
export function useEnvoiPiece() {
  const [part, setPart] = React.useState<number | null>(null);
  const controleur = React.useRef<AbortController | null>(null);
  React.useEffect(() => () => controleur.current?.abort(), []);
  const envoyer = async (id: string, fichier: File) => {
    controleur.current = new AbortController();
    setPart(0);
    const issue = await envoyerPiece(id, fichier, {
      surProgression: setPart,
      signal: controleur.current.signal,
    });
    setPart(null);
    return issue;
  };
  return { part, envoyer };
}

/** Joint la pièce d'un justificatif déjà enregistré : l'envoi part au choix du fichier. */
export function JoindrePiece({
  justificatif,
  surEnvoi,
}: {
  justificatif: Justificatif;
  surEnvoi?: (justificatif: Justificatif) => void;
}) {
  const invalider = useInvalider();
  const { part, envoyer } = useEnvoiPiece();
  const [choisi, setChoisi] = React.useState<File | null>(null);
  const [echec, setEchec] = React.useState<string | null>(null);

  async function joindre(fichier: File) {
    setChoisi(fichier);
    setEchec(null);
    const issue = await envoyer(justificatif.id, fichier);
    setChoisi(null);
    if (!issue.ok) {
      setEchec(issue.motif);
      return;
    }
    toast.success("Pièce jointe au justificatif.");
    surEnvoi?.(issue.justificatif);
    void invalider("/attendance/justifications");
  }

  return (
    <div className="flex flex-col gap-2">
      <Televersement
        libelle="Joindre une pièce"
        {...FICHIERS_ADMIS}
        fichiers={
          choisi
            ? [
                {
                  id: "piece",
                  nom: choisi.name,
                  taille: choisi.size,
                  etat: "envoi",
                  progression: part ?? undefined,
                },
              ]
            : []
        }
        desactive={choisi !== null}
        surDepot={([fichier]) => {
          if (fichier) void joindre(fichier);
        }}
      />
      {echec ? (
        <p role="alert" className="text-small text-danger">
          {echec}
        </p>
      ) : null}
    </div>
  );
}

/** Ce que l'école a reçu : le nom du fichier, et son contenu pour qui peut le lire. */
export function PieceRecue({ id, nom }: { id: string; nom: string }) {
  const { peut, souscrit } = usePermissions();
  const lisible = peut("document.read") && souscrit("documents");
  const [ouverte, setOuverte] = React.useState(false);
  const lecture = useLecture<DocumentRecu>(ouverte ? `/documents/${id}` : null);
  const document_ = ouverte ? lecture.data : undefined;
  // Tant que l'antivirus n'a pas répondu, le fichier ne s'ouvre pour personne.
  const attente =
    document_ && !document_.can_download ? document_.scan.message : null;
  return (
    <div className="flex flex-col items-start gap-2">
      <span className="flex min-w-0 items-center gap-2">
        <FileText aria-hidden="true" className="size-4.5 shrink-0 text-texte-2" />
        <span className="min-w-0 break-words">{nom}</span>
      </span>
      {lisible ? (
        <Button
          variant="secondary"
          loading={ouverte && lecture.isPending}
          loadingText="Ouverture…"
          onClick={() => {
            if (ouverte) void lecture.refetch();
            setOuverte(true);
          }}
        >
          <Eye aria-hidden="true" className="size-4.5" />
          Ouvrir la pièce
        </Button>
      ) : null}
      {attente || (ouverte && lecture.error) ? (
        <p role="status" className="text-small text-texte-2">
          {attente ?? lecture.error?.message}
        </p>
      ) : null}
      {document_?.can_download ? (
        <VisionneuseDocument
          document={document_}
          surFermeture={() => setOuverte(false)}
        />
      ) : null}
    </div>
  );
}
