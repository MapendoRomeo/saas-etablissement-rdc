"use client";

/** Employés à cocher un par un, chacun avec son motif : virements refusés d'un
 * versement, employés écartés d'un cycle. */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import { ChampCase, ChampTexte } from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ChampRechercheListe } from "@/components/patterns/liste";
import { ListeCoupee } from "@/features/paie/affichage";
import type { ParametresApi } from "@/lib/api/client";
import { useLecture, type PageApi } from "@/lib/api/requetes";

/** Saisie du formulaire, par identifiant : la case, puis le motif. */
export type Coches = Record<string, { coche?: boolean; motif?: string }>;

export const reglesCoches = z.record(
  z.string(),
  z.object({ coche: z.boolean().optional(), motif: z.string().optional() }),
);

/** Écrit sous sa ligne le motif qui manque. */
export function exigerMotifs(
  contexte: z.RefinementCtx,
  nom: string,
  coches: Coches,
  minimum: number,
  message: string,
) {
  for (const [id, { coche, motif }] of Object.entries(coches)) {
    if (coche && (motif ?? "").trim().length < minimum) {
      contexte.addIssue({ code: "custom", path: [nom, id, "motif"], message });
    }
  }
}

/** Les lignes cochées, dans l'ordre où elles partent. */
export const cochees = (coches: Coches) =>
  Object.entries(coches)
    .filter(([, { coche }]) => coche)
    .map(([id, { motif = "" }]) => ({ id, motif: motif.trim() }));

/** Le serveur nomme une ligne par son rang dans l'envoi, l'écran par l'employé. */
export const correspondancesCoches = (
  nom: string,
  liste: string,
  champ: string,
  coches: Coches,
) =>
  Object.fromEntries(
    cochees(coches).flatMap(({ id }, rang) => [
      [`${liste}.${rang}.${champ}`, `${nom}.${id}.coche`],
      [`${liste}.${rang}.reason`, `${nom}.${id}.motif`],
    ]),
  );

export function EmployesCoches<T extends { id: string }>({
  nom,
  legende,
  chemin,
  parametres,
  nomDe,
  propose = () => true,
  libelleMotif,
  avecRecherche,
}: {
  nom: string;
  legende: string;
  chemin: string;
  parametres?: ParametresApi;
  nomDe: (ligne: T) => string;
  propose?: (ligne: T) => boolean;
  libelleMotif: string;
  avecRecherche: boolean;
}) {
  const [recherche, setRecherche] = React.useState("");
  const coches = (useWatch({ name: nom }) ?? {}) as Coches;
  const lecture = useLecture<PageApi<T>>(chemin, {
    parametres: { ...parametres, q: recherche, page_size: 100 },
    garderPrecedent: true,
  });
  // Une autre recherche ne cache pas ceux que l'on a cochés : c'est la liste
  // que l'on relit avant d'enregistrer.
  const [vues, setVues] = React.useState<readonly T[]>([]);
  const nouvelles = (lecture.data?.items ?? []).filter(
    ({ id }) => !vues.some((vue) => vue.id === id),
  );
  if (nouvelles.length > 0) setVues([...vues, ...nouvelles]);
  return (
    <fieldset className="flex flex-col gap-3">
      <legend className="sr-only">{legende}</legend>
      {avecRecherche ? (
        <ChampRechercheListe
          valeur={recherche}
          surChangement={setRecherche}
          invite="Rechercher un employé"
        />
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les employés n'ont pas pu être chargés."
      >
        {(page) => (
          <>
            <ListeCoupee page={page}>
              Cherchez les autres par leur nom.
            </ListeCoupee>
            <ul className="flex max-h-96 flex-col gap-3 overflow-y-auto">
              {vues
                .filter(
                  ({ id }) =>
                    coches[id]?.coche && !page.items.some((l) => l.id === id),
                )
                .concat(page.items)
                .filter(propose)
                .map((ligne) => (
                  <li key={ligne.id} className="flex flex-col gap-2">
                    <ChampCase
                      nom={`${nom}.${ligne.id}.coche`}
                      libelle={nomDe(ligne)}
                    />
                    {coches[ligne.id]?.coche ? (
                      <ChampTexte
                        nom={`${nom}.${ligne.id}.motif`}
                        libelle={`${libelleMotif}, ${nomDe(ligne)}`}
                        maxLength={300}
                        className="pl-8"
                      />
                    ) : null}
                  </li>
                ))}
            </ul>
          </>
        )}
      </EtatLecture>
    </fieldset>
  );
}
