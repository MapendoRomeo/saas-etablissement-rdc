"use client";

/** Pièces de la paie : les ouvrir sur place, les joindre sans quitter la saisie. */

import * as React from "react";
import { FileText, Paperclip } from "lucide-react";
import { useFormContext, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { Champ, ChampRecherche } from "@/components/formulaire";
import { Alerte, ReferenceSupport } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  Televersement,
  type FichierDepose,
} from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { deposer } from "@/features/documents/depot";
import type {
  DocumentRecu,
  ReglagesDocuments,
  TypeEntite,
} from "@/features/documents/types";
import { VisionneuseDocument } from "@/features/documents/visionneuse";
import { appelApi, type ParametresApi } from "@/lib/api/client";
import { ErreurApi, useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions, useSession } from "@/lib/session";

/** Ouvre une pièce depuis une liste ; l'API ne la cite qu'à qui peut la lire. */
export function PieceOuverte({
  id,
  surFermeture,
}: {
  id: string;
  surFermeture: () => void;
}) {
  const { data, error } = useLecture<DocumentRecu>(`/documents/${id}`);
  React.useEffect(() => {
    if (!error) return;
    toast.error(error.message);
    surFermeture();
  }, [error, surFermeture]);
  return data ? (
    <VisionneuseDocument document={data} surFermeture={surFermeture} />
  ) : null;
}

/** Bouton d'une pièce ; un échec se lit sous lui, pas dans un onglet vide. */
export function PieceJointe({
  id,
  description,
}: {
  id: string | null | undefined;
  /** Nomme la pièce quand l'écran en montre plusieurs. */
  description: string;
}) {
  const { souscrit } = usePermissions();
  const [ouverte, setOuverte] = React.useState(false);
  const lecture = useLecture<DocumentRecu>(
    ouverte && id ? `/documents/${id}` : null,
  );
  if (!id || !souscrit("documents")) return null;
  const enCours = ouverte && lecture.isFetching && !lecture.data;
  return (
    <div className="flex flex-col items-start gap-2">
      <Button
        variant="secondary"
        aria-label={enCours ? undefined : description}
        loading={enCours}
        loadingText="Ouverture…"
        onClick={() => {
          if (lecture.error) void lecture.refetch();
          setOuverte(true);
        }}
      >
        <FileText aria-hidden="true" className="size-4.5" />
        Ouvrir la pièce
      </Button>
      {ouverte && lecture.error ? (
        <div
          role="alert"
          className="flex flex-col gap-1 rounded-md bg-danger-fond px-3.5 py-2.5 text-small text-danger"
        >
          {lecture.error.message}
          {lecture.error.requestId ? (
            <ReferenceSupport requestId={lecture.error.requestId} />
          ) : null}
        </div>
      ) : null}
      {ouverte && lecture.data ? (
        <VisionneuseDocument
          document={lecture.data}
          surFermeture={() => setOuverte(false)}
        />
      ) : null}
    </div>
  );
}

/** Preuve d'un versement (US-14-05). */
export function PieceDuVersement({
  id,
  reference,
}: {
  id: string | null | undefined;
  reference?: string;
}) {
  return (
    <PieceJointe
      id={id}
      description={`Ouvrir la pièce du versement${reference ? ` ${reference}` : ""}`}
    />
  );
}

/** Valeur du champ pendant l'envoi : enregistrer à ce moment perdrait la pièce. */
const ENVOI = "envoi";

/** Pièce facultative ; aucune devient `null`. */
export const pieceOptionnelle = () =>
  z
    .string()
    .refine((id) => id !== ENVOI, "Attendez la fin de l'envoi de la pièce.")
    .transform((id) => id || null);

/** Où ranger ce que l'on joint : toujours réservé à qui voit les salaires. */
export type RangementPiece = {
  type: Extract<TypeEntite, "school" | "contract">;
  id: string | null;
  titre: string;
};

const LIBELLE = "Pièce justificative";

/**
 * Pièce facultative d'une saisie de paie. Repliée au départ : la plupart des
 * lignes n'en ont pas. Le fichier part dès qu'il est choisi, la saisie le cite.
 */
export function ChampPiece({
  nom = "document_id",
  aide,
  rangement,
  recherche,
}: {
  nom?: string;
  aide?: string;
  rangement: RangementPiece;
  /** Documents déjà déposés parmi lesquels choisir. */
  recherche: ParametresApi;
}) {
  const { peut, peutTout, souscrit } = usePermissions();
  const limite = useSession().limited_permissions?.includes("document.upload");
  const { setValue } = useFormContext();
  const jointe = useWatch({ name: nom }) as string;
  const [mode, setMode] = React.useState<"replie" | "depot" | "recherche">(
    "replie",
  );
  // Un autre employé choisi remonte ce champ : la pièce du premier ne le suit pas.
  React.useEffect(() => () => setValue(nom, ""), [nom, setValue]);
  const zone = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    if (mode !== "replie") {
      // Le champ de fichier est invisible : c'est son bouton qui reçoit le focus.
      zone.current
        ?.querySelector<HTMLElement>("button, input:not([type='file'])")
        ?.focus();
    }
  }, [mode]);
  if (!souscrit("documents") || !peut("document.read")) return null;
  const depose =
    !limite &&
    peutTout([
      "document.upload",
      "salary.read",
      ...(rangement.type === "contract" ? ["contract.read"] : []),
    ]);
  if (mode === "replie") {
    return (
      <Button
        variant="ghost"
        className="self-start"
        onClick={() => setMode(depose ? "depot" : "recherche")}
      >
        <Paperclip aria-hidden="true" className="size-4.5" />
        Joindre une pièce
      </Button>
    );
  }
  return (
    <div ref={zone} className="flex flex-col gap-2">
      {mode === "depot" ? (
        <DepotDePiece nom={nom} aide={aide} rangement={rangement} />
      ) : (
        <ChampRecherche<DocumentRecu>
          nom={nom}
          libelle={LIBELLE}
          facultatif
          aide={aide}
          chemin="/documents"
          parametres={recherche}
          cleDe={(document) => document.id}
          libelleDe={(document) => document.title}
          detailDe={(document) => document.category_label}
          invite="Rechercher un document"
        />
      )}
      {depose && !jointe ? (
        <Button
          variant="ghost"
          size="sm"
          className="self-start"
          onClick={() => setMode(mode === "depot" ? "recherche" : "depot")}
        >
          {mode === "depot"
            ? "Choisir un document déjà déposé"
            : "Déposer un fichier"}
        </Button>
      ) : null}
    </div>
  );
}

const retirer = (id: string) => void appelApi("DELETE", `/documents/${id}`);

function DepotDePiece({
  nom,
  aide,
  rangement,
}: {
  nom: string;
  aide?: string;
  rangement: RangementPiece;
}) {
  const reglages = useLecture<ReglagesDocuments>("/documents/settings");
  const invalider = useInvalider();
  const [fichier, setFichier] = React.useState<FichierDepose | null>(null);
  const [echec, setEchec] = React.useState<string | null>(null);
  const controleur = React.useRef<AbortController | null>(null);
  const { isSubmitting, submitCount } = useFormContext().formState;
  const orphelin = React.useRef<string | null>(null);
  const soumise = React.useRef(false);
  React.useEffect(() => {
    soumise.current = isSubmitting || submitCount > 0;
  }, [isSubmitting, submitCount]);
  // Saisie abandonnée : l'envoi s'arrête, et le fichier que rien ne cite est retiré.
  React.useEffect(
    () => () => {
      controleur.current?.abort();
      if (orphelin.current && !soumise.current) retirer(orphelin.current);
    },
    [],
  );

  async function envoyer(choisi: File, changer: (id: string) => void) {
    const depose = { id: "piece", nom: choisi.name, taille: choisi.size };
    const { signal } = (controleur.current = new AbortController());
    setEchec(null);
    setFichier({ ...depose, etat: "envoi", progression: 0 });
    changer(ENVOI);
    try {
      const recu = await deposer(
        {
          owner_type: rangement.type,
          owner_id: rangement.id,
          category: rangement.type === "school" ? "payroll_proof" : "other",
          title: rangement.titre.slice(0, 160),
          original_filename: choisi.name,
          mime_type: choisi.type,
          size_bytes: choisi.size,
          access_level: "restricted",
        },
        choisi,
        {
          surProgression: (progression) =>
            setFichier({ ...depose, etat: "envoi", progression }),
          signal,
        },
      );
      if (signal.aborted) return retirer(recu.id);
      orphelin.current = recu.id;
      setFichier({ ...depose, etat: "pret" });
      changer(recu.id);
      void invalider("/documents");
    } catch (erreur) {
      setFichier(null);
      changer("");
      setEchec(
        erreur instanceof ErreurApi
          ? erreur.message
          : "Ce fichier n'a pas pu être envoyé. Réessayez.",
      );
    }
  }

  return (
    <EtatLecture
      lecture={reglages}
      titreErreur="Le dépôt de documents n'est pas accessible."
    >
      {(donnees) =>
        donnees.storage_available ? (
          <Champ nom={nom} libelle={LIBELLE} facultatif aide={aide}>
            {({ value, onChange, disabled }) => (
              <div className="flex flex-col gap-2">
                <Televersement
                  libelle="Choisir un fichier"
                  types={donnees.mime_types.map(({ code }) => code)}
                  formats={donnees.mime_types
                    .map(({ label }) => label)
                    .join(", ")}
                  tailleMax={donnees.max_size_bytes}
                  fichiers={fichier && value ? [fichier] : []}
                  desactive={disabled || value !== ""}
                  surDepot={([premier]) => {
                    if (premier) void envoyer(premier, onChange);
                  }}
                  surRetrait={
                    value === ENVOI
                      ? undefined
                      : () => {
                          retirer(value);
                          orphelin.current = null;
                          setFichier(null);
                          onChange("");
                        }
                  }
                />
                {fichier?.etat === "pret" ? (
                  <p className="text-caption text-texte-2">
                    {donnees.scanner_available
                      ? "Fichier reçu. Il s'ouvrira après l'analyse antivirus."
                      : "Fichier reçu. Il reste fermé tant qu'aucun antivirus n'est configuré."}
                  </p>
                ) : null}
                {echec ? (
                  <p role="alert" className="text-caption text-danger">
                    {echec}
                  </p>
                ) : null}
              </div>
            )}
          </Champ>
        ) : (
          <Alerte ton="attention" titre="Le dépôt n'est pas disponible.">
            Le stockage des documents n&apos;est pas configuré sur cette
            plateforme. Enregistrez sans pièce, ou contactez votre
            administrateur.
          </Alerte>
        )
      }
    </EtatLecture>
  );
}
