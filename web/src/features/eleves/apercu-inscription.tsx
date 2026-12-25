"use client";

/**
 * La fiche qui se remplit pendant l'inscription : ce qui est su s'écrit, ce qui
 * manque reste hachuré. Aide à relire le nom, l'âge et la place en classe avant
 * d'enregistrer. Seul cet aperçu suit la saisie, pas le formulaire entier.
 */

import type { ReactNode } from "react";
import { useFormContext, useWatch } from "react-hook-form";
import { Avancement } from "@/components/patterns/avancement";
import { Initiales } from "@/components/patterns/initiales";
import {
  LIBELLES_RELATION,
  age,
  pluriel,
} from "@/features/eleves/libelles";
import type { Classe, Relation, Tuteur } from "@/features/eleves/types";
import { aujourdhui } from "@/lib/format";

type Personne = { last_name: string; middle_name: string; first_name: string };
type Saisie = Personne & {
  birth_date: string;
  class_id: string;
  guardians: (Personne & {
    guardian_id?: string;
    relationship_type: string;
    is_primary: boolean;
  })[];
};

const nomDe = (p: Partial<Personne> | undefined) =>
  [p?.last_name, p?.middle_name, p?.first_name]
    .map((mot) => mot?.trim())
    .filter(Boolean)
    .join(" ");

/** Date complète et passée : l'âge se calcule ; sinon rien, sans erreur. */
const ageDe = (naissance: string | undefined) =>
  naissance && /^[12]\d{3}-\d\d-\d\d$/.test(naissance) && naissance <= aujourdhui()
    ? age(naissance)
    : null;

function Ligne({ manque, children }: { manque: string; children?: ReactNode }) {
  return children ? (
    <div className="animate-page">{children}</div>
  ) : (
    <div className="flex flex-col gap-1.5">
      <p className="text-caption">{manque}</p>
      <span
        aria-hidden="true"
        className="hachure h-3 w-2/3 rounded-full opacity-45"
      />
    </div>
  );
}

export function ApercuInscription({
  classes,
  reprises,
}: {
  classes: readonly Classe[];
  /** Tuteurs déjà enregistrés, par rang dans le formulaire. */
  reprises: Readonly<Record<string, Tuteur>>;
}) {
  const { control } = useFormContext<Saisie>();
  const saisie = useWatch({ control });
  const nom = nomDe(saisie);
  const ans = ageDe(saisie.birth_date);
  const tuteurs = saisie.guardians ?? [];
  const rang = Math.max(
    0,
    tuteurs.findIndex((t) => t?.is_primary),
  );
  const principal = tuteurs[rang];
  const nomTuteur = principal?.guardian_id
    ? (reprises[rang]?.person.display_name ?? "Tuteur déjà enregistré")
    : nomDe(principal);
  const lien = principal?.relationship_type as Relation | "" | undefined;
  const classe = classes.find(({ id }) => id === saisie.class_id);
  return (
    <aside
      aria-label="Aperçu de la fiche"
      className="sticky top-20 flex flex-col gap-6 self-start rounded-xl bg-ciel p-6 text-encre-ciel max-xl:hidden"
    >
      {nom ? (
        <Initiales nom={nom} taille="lg" className="ring-4 ring-fond" />
      ) : (
        <span
          aria-hidden="true"
          className="hachure size-16 rounded-full opacity-45"
        />
      )}
      <Ligne manque="Son nom">
        {nom ? (
          <>
            <p className="text-title font-semibold break-words">{nom}</p>
            {ans !== null ? (
              <p className="text-small">{pluriel(ans, "an", "ans")}</p>
            ) : null}
          </>
        ) : null}
      </Ligne>
      <Ligne manque="Qui appeler">
        {nomTuteur ? (
          <>
            <p className="text-headline font-semibold break-words">
              {nomTuteur}
            </p>
            {lien ? (
              <p className="text-small">{LIBELLES_RELATION[lien]}</p>
            ) : null}
          </>
        ) : null}
      </Ligne>
      <Ligne manque="Sa classe">
        {classe ? (
          <>
            <p className="pb-2 text-headline font-semibold">
              {classe.display_name}
            </p>
            {classe.capacity ? (
              <>
                <Avancement
                  fait={classe.student_count}
                  total={classe.capacity}
                  libelle={`${classe.student_count} places prises sur ${classe.capacity}`}
                />
                <p className="pt-1.5 text-caption">
                  {classe.student_count < classe.capacity
                    ? pluriel(
                        classe.capacity - classe.student_count,
                        "place libre",
                        "places libres",
                      )
                    : "Classe pleine"}
                </p>
              </>
            ) : null}
          </>
        ) : null}
      </Ligne>
    </aside>
  );
}
