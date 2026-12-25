"use client";

/**
 * Barre d'outils (direction artistique § 5) : fil d'Ariane et rappel du titre,
 * recherche, puis notifications et compte. Posée sur la couverture ; le contenu
 * défile dessous, dans sa feuille. Sous 1024 px, le fil se réduit au retour vers
 * l'écran parent.
 */

import * as React from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { ChevronLeft, ChevronRight, Menu, PanelLeft } from "lucide-react";
import { useEnteteCourant } from "@/components/shell/entete-contexte";
import { MenuCompte } from "@/components/shell/menu-compte";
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

      <div className="flex min-w-0 flex-1 items-center gap-2">
        {parent ? (
          <nav aria-label="Fil d'Ariane" className="min-w-0 shrink-0">
            <ol className="flex items-center text-small">
              {section ? (
                <li className="hidden items-center gap-0.5 pl-1.5 text-texte-2 lg:flex">
                  {section}
                  <ChevronRight aria-hidden="true" className="size-4 shrink-0" />
                </li>
              ) : null}
              <li>
                <Link
                  href={parent.href}
                  className={cn(
                    "inline-flex min-h-11 min-w-0 items-center gap-0.5 rounded-full pr-3 pl-1.5 font-medium text-texte-1 transition-colors hover:bg-selection-nav/55 lg:min-h-9",
                    section && "lg:pl-2.5",
                  )}
                >
                  <ChevronLeft
                    aria-hidden="true"
                    className={cn("size-4.5 shrink-0", section && "lg:hidden")}
                  />
                  <span
                    // Au téléphone, le titre rappelé passe avant le nom du parent.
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
          // Le `h1` de la page reste la référence des lecteurs d'écran.
          <span
            aria-hidden="true"
            className="animate-page truncate text-small font-semibold"
          >
            {rappel}
          </span>
        ) : null}
        {/* L'école reste nommée quand la barre latérale n'est pas là pour le
            faire ; au téléphone, le lien de retour et le titre passent avant. */}
        <span
          className={cn(
            "min-w-0 truncate text-small",
            parent || rappel
              ? "text-texte-2 max-md:hidden"
              : "font-semibold",
            barreVisible && "lg:hidden",
          )}
        >
          {session.tenant.name}
        </span>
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
