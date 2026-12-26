"use client";

/**
 * Barre d'outils (direction artistique § 5) : fil d'Ariane et rappel du titre,
 * recherche, puis notifications et compte. Posée sur la couverture ; le contenu
 * défile dessous, dans sa feuille. Sous 1024 px, le fil se réduit au retour vers
 * l'écran parent.
 *
 * L'école est toujours nommée : dans la barre latérale quand elle est là, sinon
 * ici. Au téléphone, elle passe au-dessus du retour et du titre, sur la ligne
 * qu'une feuille modale ouverte laisse encore voir.
 */

import * as React from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { ChevronLeft, ChevronRight, Menu, PanelLeft } from "lucide-react";
import { useEnteteCourant } from "@/components/shell/entete-contexte";
import { MenuCompte } from "@/components/shell/menu-compte";
import { NomEcole } from "@/components/shell/nom-ecole";
import { RechercheGlobale } from "@/components/shell/recherche-globale";
import { Cloche } from "@/features/notifications/cloche";
import {
  estFamilleSeule,
  pageExiste,
  trouverPosition,
} from "@/lib/navigation/plan";
import { useSession } from "@/lib/session/session";
import { cn } from "@/lib/utils";

const CLASSES_BOUTON =
  "inline-flex size-11 shrink-0 items-center justify-center rounded-full text-encre-toile transition-colors hover:bg-selection-nav/55 lg:size-10";

export type BarreOutilsProps = {
  surOuvertureMenu: () => void;
  barreVisible: boolean;
  surBasculeBarre: () => void;
};

export function BarreOutils({
  surOuvertureMenu,
  barreVisible,
  surBasculeBarre,
}: BarreOutilsProps) {
  const session = useSession();
  const entete = useEnteteCourant();
  const rappel = entete && !entete.titreVisible ? entete.titre : null;
  const parent = entete?.parent;
  const nomSection = trouverPosition(usePathname())?.section?.libelle;
  // Une section qui porte le nom de l'écran parent ne s'écrit qu'une fois.
  const section = nomSection === parent?.libelle ? undefined : nomSection;

  return (
    <div
      data-coque="outils"
      className="sticky top-0 z-30 flex h-13 shrink-0 items-center gap-1 bg-toile px-2 md:px-3"
    >
      <button
        type="button"
        aria-label="Ouvrir la navigation"
        aria-haspopup="dialog"
        onClick={surOuvertureMenu}
        className={cn(CLASSES_BOUTON, "lg:hidden")}
      >
        <Menu aria-hidden="true" strokeWidth={1.75} className="size-5" />
      </button>
      <button
        type="button"
        aria-label={
          barreVisible ? "Masquer la barre latérale" : "Afficher la barre latérale"
        }
        aria-expanded={barreVisible}
        onClick={surBasculeBarre}
        className={cn(CLASSES_BOUTON, "hidden lg:inline-flex")}
      >
        <PanelLeft aria-hidden="true" strokeWidth={1.75} className="size-5" />
      </button>

      <div className="flex min-w-0 flex-1 max-md:flex-col-reverse md:items-center md:gap-2">
        {parent || rappel ? (
          <div className="flex min-w-0 items-center gap-1 md:contents">
            {parent ? (
              <nav
                aria-label="Fil d'Ariane"
                className={cn("min-w-0 md:shrink-0", rappel && "shrink-0")}
              >
                <ol className="flex items-center text-small">
                  {section ? (
                    <li className="hidden items-center gap-0.5 pl-1.5 text-texte-2 lg:flex">
                      {section}
                      <ChevronRight
                        aria-hidden="true"
                        className="size-4 shrink-0"
                      />
                    </li>
                  ) : null}
                  <li className="min-w-0">
                    <Link
                      href={parent.href}
                      className={cn(
                        "relative inline-flex max-w-full min-w-0 items-center gap-0.5 rounded-full font-medium text-texte-1 transition-colors md:min-h-11 md:pr-3 md:pl-1.5 md:hover:bg-selection-nav/55 lg:min-h-9",
                        // Au téléphone, le doigt garde 44 px autour du retour.
                        "max-md:after:absolute max-md:after:-inset-x-2 max-md:after:-top-4 max-md:after:-bottom-2 max-md:after:min-w-11",
                        section && "lg:pl-2.5",
                      )}
                    >
                      <ChevronLeft
                        aria-hidden="true"
                        className={cn("size-4.5 shrink-0", section && "lg:hidden")}
                      />
                      <span
                        // Au téléphone, le titre rappelé passe avant le parent.
                        className={cn("truncate", rappel && "max-md:sr-only")}
                      >
                        {parent.libelle}
                      </span>
                    </Link>
                  </li>
                </ol>
              </nav>
            ) : null}
            {rappel ? (
              // Le `h1` de la page reste la référence des lecteurs d'écran. À côté de
              // l'école, ce rappel cède la place le premier.
              <span
                aria-hidden="true"
                className="animate-page truncate text-small font-semibold md:shrink-[9999]"
              >
                {rappel}
              </span>
            ) : null}
          </div>
        ) : null}
        <NomEcole
          nom={session.tenant.name}
          className={cn(
            "text-small",
            parent || rappel
              ? "max-md:text-micro max-md:font-medium max-md:text-encre-toile md:text-texte-2"
              : "font-semibold",
            barreVisible && "lg:hidden",
          )}
        />
      </div>

      <div className="flex shrink-0 items-center gap-0.5">
        {/* Une famille n'a que l'espace de ses enfants : rien à chercher. */}
        {estFamilleSeule(session) ? null : (
          <RechercheGlobale className="md:mr-2" />
        )}
        {pageExiste("/notifications") ? (
          <Cloche className={CLASSES_BOUTON} />
        ) : null}
        <MenuCompte />
      </div>
    </div>
  );
}
