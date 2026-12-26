"use client";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { resumeTuteur } from "@/features/eleves/champs-tuteur";
import { precisionsEleve } from "@/features/eleves/ecran-doublons";
import { pluriel } from "@/features/eleves/libelles";
import type { DoublonsProbables, Tuteur } from "@/features/eleves/types";

export type DialogueDoublonsProps = {
  doublons: DoublonsProbables | null;
  /** Ce qu'il faut vérifier avant de confirmer. */
  consigne?: string;
  /** Verbe de l'action confirmée, ex. « Créer une nouvelle fiche ». */
  libelleConfirmation: string;
  surAnnulation: () => void;
  surConfirmation: () => void;
  /** Remplace le tuteur saisi à cette position par la fiche trouvée. */
  surReutilisation?: (index: number, tuteur: Tuteur) => void;
};

/** Fiches ressemblantes trouvées par l'API : à comparer avant d'enregistrer. */
export function DialogueDoublons({
  doublons,
  consigne = "Comparez avant de créer une seconde fiche.",
  libelleConfirmation,
  surAnnulation,
  surConfirmation,
  surReutilisation,
}: DialogueDoublonsProps) {
  const eleves = doublons?.duplicates ?? [];
  const autres = doublons?.more_count ?? 0;
  const ailleurs = doublons?.outside_scope_count ?? 0;
  const tuteurs = doublons?.guardian_duplicates ?? [];
  const surEleve = eleves.length > 0 || ailleurs > 0;
  return (
    <Dialog
      open={doublons !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surAnnulation();
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {surEleve
              ? "Cet élève existe peut-être déjà"
              : "Ce tuteur existe peut-être déjà"}
          </DialogTitle>
          <DialogDescription>
            {surEleve
              ? consigne
              : "Un tuteur porte le même nom. Réutilisez sa fiche s'il s'agit de la même personne."}
          </DialogDescription>
        </DialogHeader>

        {surEleve ? (
          <ul className="flex flex-col">
            {eleves.map((eleve) => (
              <li
                key={eleve.id}
                className="flex items-center justify-between gap-4 border-b border-separateur py-2.5 last:border-b-0"
              >
                <div className="flex min-w-0 flex-col gap-0.5">
                  <span className="text-small font-medium">
                    {eleve.display_name}
                  </span>
                  <span className="text-caption text-texte-2">
                    {precisionsEleve(eleve)}
                  </span>
                  {eleve.reasons?.length ? (
                    <span className="text-caption font-medium text-texte-1">
                      {eleve.reasons.join(", ")}
                    </span>
                  ) : null}
                </div>
                <Button asChild variant="ghost">
                  {/* Nouvel onglet : la saisie en cours n'est pas perdue. */}
                  <a
                    href={`/eleves/${eleve.id}`}
                    target="_blank"
                    rel="noreferrer"
                  >
                    Voir la fiche
                    <span className="sr-only">
                      {" "}
                      de {eleve.display_name} (nouvel onglet)
                    </span>
                  </a>
                </Button>
              </li>
            ))}
            {autres > 0 ? (
              <li className="border-b border-separateur py-2.5 text-small text-texte-2 last:border-b-0">
                Et {pluriel(autres, "autre fiche semblable", "autres fiches semblables")}.
              </li>
            ) : null}
            {ailleurs > 0 ? (
              <li className="py-2.5 text-small text-texte-2">
                Une fiche semblable existe dans une classe dont vous n&apos;avez
                pas la charge. Voyez avec la direction.
              </li>
            ) : null}
          </ul>
        ) : null}

        {tuteurs.map(({ index, matches }) => (
          <div key={index} className="flex flex-col gap-1">
            {surEleve ? (
              <h3 className="text-small font-semibold">
                Tuteur déjà enregistré
              </h3>
            ) : null}
            <ul className="flex flex-col">
              {matches.map((tuteur) => (
                <li
                  key={tuteur.id}
                  className="flex items-center justify-between gap-4 border-b border-separateur py-2.5 last:border-b-0"
                >
                  <div className="flex min-w-0 flex-col gap-0.5">
                    <span className="text-small font-medium">
                      {tuteur.person.display_name}
                    </span>
                    <span className="text-caption text-texte-2">
                      {resumeTuteur(tuteur) || "Aucune coordonnée"}
                    </span>
                  </div>
                  <Button
                    variant="ghost"
                    onClick={() => surReutilisation?.(index, tuteur)}
                  >
                    Utiliser cette fiche
                  </Button>
                </li>
              ))}
            </ul>
          </div>
        ))}

        <DialogFooter>
          <Button variant="secondary" onClick={surAnnulation}>
            Revenir à la saisie
          </Button>
          <Button onClick={surConfirmation}>{libelleConfirmation}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
