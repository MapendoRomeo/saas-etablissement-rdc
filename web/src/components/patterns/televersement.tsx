"use client";

import * as React from "react";
import {
  CircleAlert,
  CircleCheck,
  FileText,
  Loader2,
  Upload,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** « 1,4 Mo », « 320 Ko ». */
export function formatTaille(octets: number): string {
  const [valeur, unite] =
    octets >= 1_048_576
      ? [octets / 1_048_576, "Mo"]
      : [Math.max(1, octets / 1_024), "Ko"];
  return `${new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 1 }).format(valeur)}\u00a0${unite}`;
}

/**
 * Envoie un fichier vers une adresse signée, avec sa progression réelle.
 * `fetch` ne sait pas mesurer un envoi, d'où `XMLHttpRequest`.
 */
export function envoyerFichier(
  url: string,
  fichier: File,
  options: {
    surProgression?: (part: number) => void;
    entetes?: Record<string, string>;
    signal?: AbortSignal;
  } = {},
): Promise<boolean> {
  return new Promise((resoudre) => {
    const requete = new XMLHttpRequest();
    requete.open("PUT", url);
    const entetes = { "Content-Type": fichier.type, ...options.entetes };
    for (const [nom, valeur] of Object.entries(entetes)) {
      if (valeur) requete.setRequestHeader(nom, valeur);
    }
    requete.upload.onprogress = ({ lengthComputable, loaded, total }) => {
      if (lengthComputable) options.surProgression?.(loaded / total);
    };
    requete.onload = () =>
      resoudre(requete.status >= 200 && requete.status < 300);
    requete.onerror = () => resoudre(false);
    requete.onabort = () => resoudre(false);
    options.signal?.addEventListener("abort", () => requete.abort());
    requete.send(fichier);
  });
}

export type FichierDepose = {
  id: string;
  nom: string;
  taille: number;
  etat: "envoi" | "analyse" | "pret" | "refuse";
  /** De 0 à 1, pendant l'envoi. */
  progression?: number;
  /** Motif lisible d'un refus. */
  motif?: string;
};

export type TeleversementProps = {
  libelle: string;
  /** Types MIME acceptés, ex. `["application/pdf", "image/jpeg"]`. */
  types: readonly string[];
  /** Formats en clair, ex. « PDF, JPEG ou PNG ». */
  formats: string;
  tailleMax: number;
  fichiers: readonly FichierDepose[];
  surDepot: (fichiers: File[]) => void;
  surRetrait?: (id: string) => void;
  multiple?: boolean;
  desactive?: boolean;
  className?: string;
};

/**
 * Dépôt de fichiers par glisser-déposer ou sélection. Le type et la taille sont
 * vérifiés avant l'envoi ; l'API les revérifie.
 */
export function Televersement({
  libelle,
  types,
  formats,
  tailleMax,
  fichiers,
  surDepot,
  surRetrait,
  multiple = false,
  desactive = false,
  className,
}: TeleversementProps) {
  const refChamp = React.useRef<HTMLInputElement>(null);
  const idAide = React.useId();
  const [survole, setSurvole] = React.useState(false);
  const [refus, setRefus] = React.useState<string[]>([]);

  function recevoir(liste: FileList | null) {
    const recus = Array.from(liste ?? []).slice(0, multiple ? undefined : 1);
    const motifs: string[] = [];
    const valides = recus.filter((fichier) => {
      if (!types.includes(fichier.type)) {
        motifs.push(`${fichier.name} : format non accepté (${formats}).`);
        return false;
      }
      if (fichier.size > tailleMax) {
        motifs.push(
          `${fichier.name} : ${formatTaille(fichier.size)}, au-delà des ${formatTaille(tailleMax)} autorisés.`,
        );
        return false;
      }
      return true;
    });
    setRefus(motifs);
    if (valides.length > 0) surDepot(valides);
    // Permet de reprendre le même fichier après l'avoir retiré.
    if (refChamp.current) refChamp.current.value = "";
  }

  return (
    <div className={cn("flex flex-col gap-3", className)}>
      <div
        onDragOver={(evenement) => {
          evenement.preventDefault();
          if (!desactive) setSurvole(true);
        }}
        onDragLeave={() => setSurvole(false)}
        onDrop={(evenement) => {
          evenement.preventDefault();
          setSurvole(false);
          if (!desactive) recevoir(evenement.dataTransfer.files);
        }}
        className={cn(
          "flex flex-col items-center gap-3 rounded-xl border-2 border-dashed border-separateur bg-structure px-4 py-8 text-center transition-colors",
          survole && "border-action bg-selection",
          desactive && "opacity-60",
        )}
      >
        <input
          ref={refChamp}
          type="file"
          accept={types.join(",")}
          multiple={multiple}
          disabled={desactive}
          onChange={(evenement) => recevoir(evenement.target.files)}
          aria-label={libelle}
          aria-describedby={idAide}
          tabIndex={-1}
          className="sr-only"
        />
        <span
          aria-hidden="true"
          className={cn(
            "inline-flex size-12 items-center justify-center rounded-full bg-fond text-action transition-transform duration-200 ease-ressort",
            survole && "-translate-y-1 scale-110",
          )}
        >
          <Upload strokeWidth={1.9} className="size-5.5" />
        </span>
        <Button
          variant="secondary"
          disabled={desactive}
          aria-describedby={idAide}
          onClick={() => refChamp.current?.click()}
        >
          {libelle}
        </Button>
        <p id={idAide} className="text-caption text-texte-2">
          ou déposez {multiple ? "vos fichiers" : "votre fichier"} ici ·{" "}
          {formats}, {formatTaille(tailleMax)} au plus
        </p>
      </div>

      {refus.length > 0 ? (
        <ul role="alert" className="flex flex-col gap-1">
          {refus.map((motif) => (
            <li key={motif} className="text-caption text-danger">
              {motif}
            </li>
          ))}
        </ul>
      ) : null}

      {fichiers.length > 0 ? (
        <ul className="flex flex-col" aria-label="Fichiers">
          {fichiers.map((fichier) => {
            const part = Math.round((fichier.progression ?? 0) * 100);
            return (
              <li
                key={fichier.id}
                className="flex min-h-14 items-center gap-3 border-b border-separateur py-2.5 text-small last:border-b-0"
              >
                <span
                  aria-hidden="true"
                  className="inline-flex size-10 shrink-0 items-center justify-center rounded-md bg-structure text-texte-2"
                >
                  <FileText strokeWidth={1.9} className="size-5" />
                </span>
                <div className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="truncate font-semibold">{fichier.nom}</span>
                  {fichier.etat === "envoi" ? (
                    <span
                      role="progressbar"
                      aria-label={`Envoi de ${fichier.nom}`}
                      aria-valuenow={part}
                      aria-valuemin={0}
                      aria-valuemax={100}
                      className="flex h-2 w-full max-w-60 gap-0.5 overflow-hidden rounded-full text-action"
                    >
                      <span
                        style={{ width: `${part}%` }}
                        className="rounded-full bg-current transition-[width] duration-200 ease-out"
                      />
                      <span className="hachure flex-1 rounded-full opacity-45" />
                    </span>
                  ) : (
                    <EtatFichier fichier={fichier} />
                  )}
                </div>
                {surRetrait ? (
                  <Button
                    variant="ghost"
                    size="icone"
                    aria-label={`Retirer ${fichier.nom}`}
                    onClick={() => surRetrait(fichier.id)}
                  >
                    <X aria-hidden="true" className="size-4.5" />
                  </Button>
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : null}
      <p role="status" className="sr-only">
        {fichiers
          .filter(({ etat }) => etat === "pret" || etat === "refuse")
          .map(({ nom, etat, motif }) =>
            etat === "pret"
              ? `${nom} : prêt.`
              : `${nom} : ${motif ?? "fichier refusé."}`,
          )
          .join(" ")}
      </p>
    </div>
  );
}

function EtatFichier({ fichier }: { fichier: FichierDepose }) {
  if (fichier.etat === "refuse") {
    return (
      <span className="flex items-center gap-1 text-caption text-danger">
        <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
        {fichier.motif ?? "Fichier refusé."}
      </span>
    );
  }
  if (fichier.etat === "analyse") {
    return (
      <span
        role="status"
        className="flex items-center gap-1 text-caption text-texte-2"
      >
        <Loader2 aria-hidden="true" className="size-4 shrink-0 animate-spin" />
        Analyse de sécurité en cours…
      </span>
    );
  }
  return (
    <span className="flex items-center gap-1 text-caption text-texte-2">
      <CircleCheck
        aria-hidden="true"
        className="size-4 shrink-0 text-succes"
      />
      {formatTaille(fichier.taille)}
    </span>
  );
}
