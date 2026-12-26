"use client";

/** Photo d'un élève : la prendre au téléphone ou la choisir, la cadrer, la retirer. */

import * as React from "react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { Fenetre } from "@/features/eleves/dialogues-inscription";
import { LECTURES_ELEVES } from "@/features/eleves/donnees";
import { PhotoEleve } from "@/features/eleves/photo-eleve";
import { recadrer } from "@/features/eleves/recadrage";
import type { Eleve } from "@/features/eleves/types";
import { useEcriture } from "@/lib/api/requetes";

/** Un visage est le plus souvent dans la moitié haute d'une photo de téléphone. */
const CADRAGE_INITIAL = 35;

export function DialoguePhoto({
  eleve,
  surFermeture,
}: {
  eleve: Eleve;
  surFermeture: () => void;
}) {
  const champ = React.useRef<HTMLInputElement>(null);
  const idCadrage = React.useId();
  const [fichier, setFichier] = React.useState<File | null>(null);
  const [cadrage, setCadrage] = React.useState(CADRAGE_INITIAL);
  const [apercu, setApercu] = React.useState<string | null>(null);
  const [illisible, setIllisible] = React.useState(false);

  React.useEffect(() => {
    if (!fichier) return;
    let actif = true;
    recadrer(fichier, cadrage / 100).then(
      (url) => {
        if (actif) setApercu(url);
      },
      () => {
        if (!actif) return;
        setApercu(null);
        setIllisible(true);
      },
    );
    return () => {
      actif = false;
    };
  }, [fichier, cadrage]);

  const chemin = `/students/${eleve.id}/photo`;
  const enregistrer = useEcriture<string>({
    methode: "PUT",
    chemin,
    corps: (url) => ({ content_base64: url.slice(url.indexOf(",") + 1) }),
    invalide: LECTURES_ELEVES,
    succes: "Photo enregistrée.",
    apresSucces: surFermeture,
  });
  const retirer = useEcriture<void>({
    methode: "DELETE",
    chemin,
    corps: () => undefined,
    invalide: LECTURES_ELEVES,
    succes: "Photo retirée.",
    apresSucces: surFermeture,
  });
  const erreur = enregistrer.error ?? retirer.error;
  const occupe = enregistrer.isPending || retirer.isPending;

  return (
    <Fenetre
      titre={`Photo de ${eleve.display_name}`}
      description="Facultative. Elle se voit avec la fiche de l'élève, par les mêmes personnes."
      surFermeture={surFermeture}
    >
      <div className="flex flex-col gap-5">
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
          {apercu ? (
            // eslint-disable-next-line @next/next/no-img-element -- lue en mémoire
            <img
              src={apercu}
              alt="Aperçu de la nouvelle photo"
              className="size-24 shrink-0 rounded-full bg-structure object-cover"
            />
          ) : (
            <PhotoEleve
              id={eleve.id}
              nom={eleve.display_name}
              version={eleve.photo_version}
              taille="lg"
              className="size-24"
            />
          )}
          <input
            ref={champ}
            type="file"
            // Un téléphone propose alors l'appareil photo ou la galerie.
            accept="image/jpeg,image/png"
            aria-label="Choisir une photo"
            className="sr-only"
            tabIndex={-1}
            onChange={(evenement) => {
              const choisi = evenement.target.files?.[0];
              // Choisir deux fois le même fichier doit rester possible.
              evenement.target.value = "";
              if (!choisi) return;
              setIllisible(false);
              setCadrage(CADRAGE_INITIAL);
              setFichier(choisi);
            }}
          />
          <Button
            variant="secondary"
            disabled={occupe}
            onClick={() => champ.current?.click()}
          >
            {apercu || eleve.photo_version
              ? "Choisir une autre photo"
              : "Prendre ou choisir une photo"}
          </Button>
        </div>
        {apercu ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor={idCadrage} className="text-small font-semibold">
              Cadrage
            </label>
            <input
              id={idCadrage}
              type="range"
              min={0}
              max={100}
              value={cadrage}
              disabled={occupe}
              onChange={(evenement) => setCadrage(Number(evenement.target.value))}
              className="h-11 w-full accent-action"
            />
            <p className="text-caption text-texte-2">
              Déplacez le curseur pour centrer le visage.
            </p>
          </div>
        ) : null}
        {illisible ? (
          <Alerte ton="attention" titre="Cette image ne s'ouvre pas.">
            Choisissez une photo en JPEG ou en PNG.
          </Alerte>
        ) : null}
        {erreur ? (
          <AlerteErreur
            titre={erreur.message}
            details={erreur.details}
            requestId={erreur.requestId}
          />
        ) : null}
        <div className="flex flex-wrap justify-end gap-2">
          {eleve.photo_version ? (
            <Button
              variant="ghost"
              loading={retirer.isPending}
              loadingText="Retrait…"
              disabled={enregistrer.isPending}
              onClick={() => retirer.mutate()}
            >
              Retirer la photo
            </Button>
          ) : null}
          <Button
            loading={enregistrer.isPending}
            loadingText="Enregistrement…"
            disabled={!apercu || retirer.isPending}
            onClick={() => {
              if (apercu) enregistrer.mutate(apercu);
            }}
          >
            Enregistrer la photo
          </Button>
        </div>
      </div>
    </Fenetre>
  );
}
