"use client";

/** L'essentiel d'une classe : ses places, son titulaire, ses cours pourvus. */

import type { CSSProperties, ReactNode } from "react";
import { APLATS } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { aplatAnnee } from "@/features/academic/couleurs";
import { useCoursClasse } from "@/features/academic/cours-classe";
import { places } from "@/features/academic/tuile-classe";
import { compter, type Classe } from "@/features/academic/types";
import { cn } from "@/lib/utils";

/** Au-delà, les sièges ne se comptent plus : une barre. */
const SIEGES_MAX = 100;

/** Un siège par place : occupé, il est plein ; libre, il est hachuré. */
function Sieges({ classe }: { classe: Classe }) {
  const { student_count: inscrits } = classe;
  const capacite = classe.capacity ?? inscrits;
  const total = Math.max(capacite, inscrits);
  if (total > SIEGES_MAX) {
    return <Avancement fait={inscrits} total={capacite} libelle="" />;
  }
  // Des rangées égales : pas de siège seul sur la dernière.
  const rangees = total > 40 ? 3 : 2;
  const colonnes = {
    "--sieges": Math.ceil(total / rangees),
    "--sieges-tel": Math.ceil(total / (rangees + 1)),
  } as CSSProperties;
  return (
    <div
      className="grid grid-cols-[repeat(var(--sieges-tel),minmax(0,1.5rem))] gap-1 md:grid-cols-[repeat(var(--sieges),minmax(0,1.5rem))] md:gap-1.5"
      style={colonnes}
    >
      {Array.from({ length: total }, (_, rang) => (
        <span
          key={rang}
          className={cn(
            "aspect-square",
            total > 40 ? "rounded-[5px]" : "rounded-sm",
            rang >= inscrits
              ? "hachure opacity-45"
              : rang < capacite
                ? "bg-current"
                : // Élève en trop : un siège qui n'existe pas.
                  "border-2 border-current",
          )}
        />
      ))}
    </div>
  );
}

/** La phrase est lue, le dessin est montré : l'un ne répète pas l'autre. */
function Repere({
  phrase,
  titre,
  className,
  children,
}: {
  phrase: string;
  titre: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <li className={cn("min-w-0 rounded-xl bg-structure p-5", className)}>
      <p className="sr-only">{phrase}</p>
      <div aria-hidden="true" className="flex h-full flex-col gap-4">
        <p className="text-small font-semibold">{titre}</p>
        {children}
      </div>
    </li>
  );
}

export function ReperesClasse({ classe }: { classe: Classe }) {
  const lecture = useCoursClasse(classe.id);
  const cours = lecture.data?.items.filter(({ active }) => active);
  const nombre = cours?.length ?? classe.course_count;
  const aPourvoir = cours?.filter(({ teacher }) => teacher === null).length ?? 0;
  const titulaire = classe.homeroom_teacher?.display_name;
  const pourvus =
    nombre === 0
      ? "Aucun cours pour l'instant"
      : aPourvoir > 0
        ? `${aPourvoir} sans enseignant`
        : "Chaque cours a son enseignant";
  return (
    <ul
      aria-label="L'essentiel de la classe"
      className="grid gap-3 md:grid-cols-2 lg:grid-cols-4"
    >
      <Repere
        phrase={`${compter(classe.student_count, "élève")}${
          classe.capacity === null ? "" : ` pour ${classe.capacity} places`
        }`}
        titre="Effectif"
        className={cn("md:col-span-2", APLATS[aplatAnnee(classe.grade.name)])}
      >
        <div className="mt-auto flex flex-wrap items-baseline justify-between gap-x-4">
          <GrandChiffre>{compter(classe.student_count, "élève")}</GrandChiffre>
          <span className="text-small font-medium">{places(classe)}</span>
        </div>
        <Sieges classe={classe} />
      </Repere>
      <Repere
        phrase={titulaire ? `Titulaire : ${titulaire}` : "Sans titulaire"}
        titre="Titulaire"
      >
        {titulaire ? (
          <div className="mt-auto flex flex-col gap-3">
            <Initiales nom={titulaire} taille="lg" />
            <span className="text-headline font-semibold break-words">
              {titulaire}
            </span>
          </div>
        ) : (
          <div className="mt-auto flex flex-col gap-3">
            <span className="hachure size-16 rounded-full text-texte-3 opacity-45" />
            <span className="text-headline text-texte-2">À désigner</span>
          </div>
        )}
      </Repere>
      <Repere
        phrase={`${nombre} cours. ${pourvus}.`}
        titre="Cours"
      >
        <div className="mt-auto flex flex-col gap-2">
          <GrandChiffre>{`${nombre} cours`}</GrandChiffre>
          {cours && nombre > 0 ? (
            <Avancement
              fait={nombre - aPourvoir}
              total={nombre}
              libelle={pourvus}
              className="text-action"
            />
          ) : null}
          <span className="text-caption text-texte-2">{pourvus}</span>
        </div>
      </Repere>
    </ul>
  );
}
