"use client";

/**
 * Création d'une personne sans doublon : l'API refuse un homonyme probable
 * (`POSSIBLE_DUPLICATE`) et rend les fiches du même nom. L'utilisateur rattache
 * la bonne, ou confirme qu'il s'agit de quelqu'un d'autre.
 */

import * as React from "react";
import Link from "next/link";
import { AlerteErreur } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Homonyme } from "@/features/personnel/types";
import { ErreurApi } from "@/lib/api/requetes";

const PROFILS: Record<string, string> = {
  employee: "employé",
  teacher: "enseignant",
  guardian: "parent d'élève",
};

/** Ce que l'utilisateur a décidé face à un homonyme. */
export type ChoixIdentite = { person_id?: string; allow_duplicate?: boolean };

function lireHomonymes(erreur: unknown): Homonyme[] | null {
  if (!(erreur instanceof ErreurApi) || erreur.code !== "POSSIBLE_DUPLICATE") {
    return null;
  }
  const donnees = erreur.data as { candidates?: Homonyme[] } | undefined;
  return donnees?.candidates ?? null;
}

/**
 * Enveloppe une création : `envoyer` se passe au formulaire, `dialogue` se
 * rend à côté. Une autre erreur suit le chemin habituel du formulaire.
 */
export function useCreationSansDoublon<TSaisie extends object>(
  creer: (saisie: TSaisie & ChoixIdentite) => Promise<unknown>,
) {
  const [attente, setAttente] = React.useState<{
    saisie: TSaisie;
    homonymes: Homonyme[];
  } | null>(null);
  const [enCours, setEnCours] = React.useState(false);
  const [refus, setRefus] = React.useState<ErreurApi | null>(null);

  async function envoyer(saisie: TSaisie) {
    try {
      await creer(saisie);
    } catch (erreur) {
      const homonymes = lireHomonymes(erreur);
      if (!homonymes) throw erreur;
      setRefus(null);
      setAttente({ saisie, homonymes });
    }
  }

  async function confirmer(choix: ChoixIdentite) {
    if (!attente) return;
    setEnCours(true);
    setRefus(null);
    try {
      await creer({ ...attente.saisie, ...choix });
      setAttente(null);
    } catch (erreur) {
      if (!(erreur instanceof ErreurApi)) throw erreur;
      setRefus(erreur);
    } finally {
      setEnCours(false);
    }
  }

  const dialogue = (
    <Dialog
      open={attente !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert && !enCours) setAttente(null);
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Cette personne est-elle déjà connue ?</DialogTitle>
          <DialogDescription>
            Une fiche porte le même nom. Si c&apos;est la même personne,
            choisissez-la : son identité et son compte sont repris.
          </DialogDescription>
        </DialogHeader>
        <ul className="flex flex-col">
          {(attente?.homonymes ?? []).map(
            ({ person, employee_id, profiles }) => (
              <li
                key={person.id}
                className="flex min-h-12 flex-wrap items-center justify-between gap-3 border-b border-separateur py-2 last:border-b-0"
              >
                <span className="flex flex-col">
                  <span className="text-small font-medium">
                    {person.display_name}
                  </span>
                  <span className="text-caption text-texte-2">
                    {profiles
                      .map((profil) => PROFILS[profil] ?? profil)
                      .join(", ") || "sans profil"}
                  </span>
                </span>
                {employee_id ? (
                  <Button asChild variant="ghost">
                    <Link href={`/personnel/${employee_id}`}>
                      Ouvrir sa fiche
                    </Link>
                  </Button>
                ) : (
                  <Button
                    variant="secondary"
                    disabled={enCours}
                    onClick={() => void confirmer({ person_id: person.id })}
                  >
                    C&apos;est cette personne
                  </Button>
                )}
              </li>
            ),
          )}
        </ul>
        {refus ? (
          <AlerteErreur
            titre={refus.message}
            details={refus.details}
            requestId={refus.requestId}
          />
        ) : null}
        <DialogFooter>
          <Button
            variant="secondary"
            disabled={enCours}
            onClick={() => setAttente(null)}
          >
            Annuler
          </Button>
          <Button
            loading={enCours}
            onClick={() => void confirmer({ allow_duplicate: true })}
          >
            Créer une autre personne
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );

  return { envoyer, dialogue };
}
