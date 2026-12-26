"use client";

/**
 * Barre latérale (direction artistique § 5) : contexte de travail en tête,
 * puis sections selon les permissions. Deux niveaux au maximum.
 */

import * as React from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { ChevronRight } from "lucide-react";
import { SelecteurContexte } from "@/components/shell/selecteur-contexte";
import { CompteurDemandes } from "@/features/demandes/compteur-demandes";
import {
  navigationVisible,
  trouverPosition,
  type EntreeNavigation,
  type SectionNavigation,
} from "@/lib/navigation/plan";
import { useSession } from "@/lib/session/session";
import { cn } from "@/lib/utils";

const CLASSES_ELEMENT = [
  "flex min-h-11 w-full items-center gap-2.5 rounded-full px-3 text-left text-small font-medium text-texte-1 transition-colors lg:min-h-9",
  "hover:bg-selection-nav/45 focus-visible:outline-offset-0",
  "aria-[current=page]:bg-selection-nav aria-[current=page]:font-semibold aria-[current=page]:shadow-posee",
].join(" ");

function LienNavigation({
  entree,
  actif,
  icone: Icone,
  retrait = false,
}: {
  entree: EntreeNavigation;
  actif: boolean;
  icone?: SectionNavigation["icone"];
  retrait?: boolean;
}) {
  return (
    <Link
      href={entree.href}
      aria-current={actif ? "page" : undefined}
      className={cn(CLASSES_ELEMENT, retrait && "pl-10")}
    >
      {Icone ? (
        <Icone
          aria-hidden="true"
          strokeWidth={1.75}
          className={cn(
            "size-4.5 shrink-0",
            actif ? "text-action" : "text-encre-toile",
          )}
        />
      ) : null}
      <span className="truncate">{entree.libelle}</span>
      {entree.href === "/plateforme/demandes" ? <CompteurDemandes /> : null}
    </Link>
  );
}

function Section({
  section,
  hrefActif,
}: {
  section: SectionNavigation;
  hrefActif: string | undefined;
}) {
  const contientActif = section.entrees.some((e) => e.href === hrefActif);
  const [choix, setChoix] = React.useState<boolean | null>(null);
  const ouverte = choix ?? contientActif;
  const idListe = React.useId();
  const Icone = section.icone;

  // Entrer dans une section l'ouvre, même si elle avait été repliée.
  const [etaitActive, setEtaitActive] = React.useState(contientActif);
  if (etaitActive !== contientActif) {
    setEtaitActive(contientActif);
    setChoix(null);
  }

  return (
    <li>
      <button
        type="button"
        aria-expanded={ouverte}
        aria-controls={idListe}
        onClick={() => setChoix(!ouverte)}
        className={CLASSES_ELEMENT}
      >
        <Icone
          aria-hidden="true"
          strokeWidth={1.75}
          className="size-4.5 shrink-0 text-encre-toile"
        />
        <span className="flex-1 truncate">{section.libelle}</span>
        <ChevronRight
          aria-hidden="true"
          className={cn(
            "size-4 shrink-0 text-texte-2 transition-transform duration-200 ease-out",
            ouverte && "rotate-90",
          )}
        />
      </button>
      <ul id={idListe} hidden={!ouverte} className="mt-0.5 flex flex-col gap-0.5">
        {section.entrees.map((entree) => (
          <li key={entree.href}>
            <LienNavigation
              entree={entree}
              actif={entree.href === hrefActif}
              retrait
            />
          </li>
        ))}
      </ul>
    </li>
  );
}

/** `/finances` porte le nom de sa section ; `/finances/taux`, le sien. */
function entreeSeule(section: SectionNavigation): EntreeNavigation {
  const entree = section.entrees[0]!;
  const racine = entree.href.lastIndexOf("/") === 0;
  return racine ? { ...entree, libelle: section.libelle } : entree;
}

export function ContenuBarreLaterale({ className }: { className?: string }) {
  const session = useSession();
  const chemin = usePathname();
  const sections = React.useMemo(() => navigationVisible(session), [session]);
  const hrefActif = trouverPosition(chemin)?.entree.href;

  return (
    <div className={cn("flex min-h-0 flex-1 flex-col", className)}>
      <SelecteurContexte />
      <nav
        aria-label="Navigation principale"
        className="min-h-0 flex-1 overflow-y-auto px-3 pt-4 pb-6"
      >
        <ul className="flex flex-col gap-0.5">
          {sections.map((section) =>
            section.entrees.length === 1 ? (
              <li key={section.cle}>
                <LienNavigation
                  entree={entreeSeule(section)}
                  icone={section.icone}
                  actif={section.entrees[0]!.href === hrefActif}
                />
              </li>
            ) : (
              <Section
                key={section.cle}
                section={section}
                hrefActif={hrefActif}
              />
            ),
          )}
        </ul>
      </nav>
    </div>
  );
}
