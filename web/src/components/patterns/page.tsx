"use client";

/**
 * Structure d'une page (direction artistique § 8) : contenu posé sur la feuille,
 * tout aligné sur le même bord gauche, un seul titre et une seule action
 * pleine. Le parent et le rappel du titre s'affichent dans la barre d'outils.
 */

import * as React from "react";
import { usePathname } from "next/navigation";
import {
  useDefinirEntete,
  type LienParent,
} from "@/components/shell/entete-contexte";
import { pageExiste, trouverPosition } from "@/lib/navigation/plan";
import { cn } from "@/lib/utils";

export type EntetePageProps = {
  /** Texte simple : il est aussi rappelé dans la barre d'outils. */
  titre: string;
  /**
   * Second temps du titre, en gris sur la même ligne : un nombre, une classe,
   * une période. Court ; le nom accessible du titre ne change pas.
   */
  precision?: React.ReactNode;
  /** Devant le titre d'une fiche : `Initiales`, ou un aplat. */
  avant?: React.ReactNode;
  /**
   * Fil de contexte sous le titre : classe, période, échéance, effectif…
   * Une liste est séparée par des points médians ; les vides sont ignorés.
   */
  contexte?: React.ReactNode | readonly React.ReactNode[];
  /** Une action pleine au plus, une neutre, puis un menu. */
  actions?: React.ReactNode;
  /**
   * Écran parent. Déduit du plan de navigation pour une page de détail ;
   * `null` pour n'en afficher aucun.
   */
  parent?: LienParent | null;
  /** Onglets rattachés à l'en-tête. */
  children?: React.ReactNode;
  className?: string;
};

/** Une page de premier niveau n'a pas de parent ; un détail a son entrée. */
function parentDuPlan(chemin: string): LienParent | null {
  const position = trouverPosition(chemin);
  if (!position || position.entree.href === chemin) return null;
  const { href, libelle } = position.entree;
  return pageExiste(href) ? { href, libelle } : null;
}

function LigneContexte({ contexte }: Pick<EntetePageProps, "contexte">) {
  const elements = (Array.isArray(contexte) ? contexte : [contexte]).filter(
    (element) => element !== null && element !== undefined && element !== "",
  );
  if (elements.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-small text-texte-2">
      {elements.map((element, index) => (
        <React.Fragment key={index}>
          {index > 0 ? <span aria-hidden="true">·</span> : null}
          <span className="inline-flex items-center">{element}</span>
        </React.Fragment>
      ))}
    </div>
  );
}

export function EntetePage({
  titre,
  precision,
  avant,
  contexte,
  actions,
  parent,
  children,
  className,
}: EntetePageProps) {
  const chemin = usePathname();
  const refTitre = React.useRef<HTMLHeadingElement>(null);
  const [titreVisible, setTitreVisible] = React.useState(true);
  const definir = useDefinirEntete();
  const deduit = parentDuPlan(chemin);
  const retenu = parent === undefined ? deduit : parent;
  const hrefParent = retenu?.href;
  const libelleParent = retenu?.libelle;

  React.useEffect(() => {
    definir?.({
      titre,
      titreVisible,
      parent:
        hrefParent && libelleParent
          ? { href: hrefParent, libelle: libelleParent }
          : null,
    });
  }, [definir, titre, titreVisible, hrefParent, libelleParent]);
  React.useEffect(() => () => definir?.(null), [definir]);

  React.useEffect(() => {
    const element = refTitre.current;
    if (!element || typeof IntersectionObserver === "undefined") return;
    const observateur = new IntersectionObserver(
      ([entree]) => setTitreVisible(entree?.isIntersecting ?? true),
      // La barre d'outils (52 px) recouvre le haut de la zone de défilement.
      { rootMargin: "-52px 0px 0px 0px" },
    );
    observateur.observe(element);
    return () => observateur.disconnect();
  }, []);

  return (
    <header className={cn("flex flex-col gap-4", className)}>
      <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
        {/* Un long contexte passe à la ligne sous le titre au lieu de chasser les
            actions. */}
        <div className="flex min-w-0 flex-1 basis-72 items-center gap-4">
          {avant}
          <div className="flex min-w-0 flex-col gap-1.5">
            <div className="flex flex-wrap items-baseline gap-x-2.5">
              <h1
                ref={refTitre}
                className="text-heading font-semibold break-words text-texte-1"
              >
                {titre}
              </h1>
              {precision ? (
                <p className="text-heading font-medium text-texte-3">
                  {precision}
                </p>
              ) : null}
            </div>
            <LigneContexte contexte={contexte} />
          </div>
        </div>
        {actions ? (
          // Bornée à l'écran : au téléphone, une troisième action passe à la ligne au
          // lieu de sortir à droite.
          <div className="flex max-w-full shrink-0 flex-wrap items-center gap-2 md:pt-0.5">
            {actions}
          </div>
        ) : null}
      </div>
      {children}
    </header>
  );
}

const LARGEURS = {
  /** Tableau, grille de saisie, journal. */
  tableau: "max-w-page",
  fiche: "max-w-fiche",
  formulaire: "max-w-formulaire",
  texte: "max-w-texte",
} as const;

export type CorpsPageProps = React.ComponentProps<"div"> & {
  largeur?: keyof typeof LARGEURS;
};

/** Conteneur de page : marges, largeur utile et rythme vertical. */
export function CorpsPage({
  largeur = "tableau",
  className,
  ...props
}: CorpsPageProps) {
  return (
    <div className="px-4 pt-7 pb-12 md:px-8 md:pt-9 xl:px-10">
      <div
        data-slot="corps-page"
        className={cn("flex w-full flex-col gap-7", LARGEURS[largeur], className)}
        {...props}
      />
    </div>
  );
}

export type SectionPageProps = Omit<
  React.ComponentProps<"section">,
  "title"
> & {
  titre?: React.ReactNode;
  aide?: React.ReactNode;
  actions?: React.ReactNode;
};

/** Section : l'espace et le titre la délimitent, jamais un cadre. */
export function SectionPage({
  titre,
  aide,
  actions,
  className,
  children,
  ...props
}: SectionPageProps) {
  const idTitre = React.useId();
  return (
    <section
      aria-labelledby={titre ? idTitre : undefined}
      className={cn("flex flex-col gap-4 not-first:mt-3", className)}
      {...props}
    >
      {titre || actions ? (
        <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
          <div className="flex min-w-0 flex-col gap-0.5">
            {titre ? (
              <h2 id={idTitre} className="text-title font-semibold">
                {titre}
              </h2>
            ) : null}
            {aide ? <p className="text-small text-texte-2">{aide}</p> : null}
          </div>
          {actions ? (
            <div className="flex flex-wrap items-center gap-2">{actions}</div>
          ) : null}
        </div>
      ) : null}
      {children}
    </section>
  );
}

export type ElementDefinition = {
  libelle: string;
  /** `null` ou vide : affiché « Non renseigné ». */
  valeur: React.ReactNode;
};

/** Fiche en lecture : libellé à gauche, valeur à droite (§ 8.2). */
export function ListeDefinitions({
  elements,
  className,
}: {
  elements: readonly ElementDefinition[];
  className?: string;
}) {
  return (
    <dl className={cn("flex flex-col", className)}>
      {elements.map(({ libelle, valeur }) => (
        <div
          key={libelle}
          className="flex min-h-11 flex-col gap-x-4 border-b border-separateur py-2.5 last:border-b-0 md:flex-row"
        >
          <dt className="shrink-0 text-small text-texte-2 md:w-45">{libelle}</dt>
          <dd className="min-w-0 text-small font-medium break-words text-texte-1">
            {valeur === null || valeur === undefined || valeur === "" ? (
              <span className="font-normal text-texte-3">Non renseigné</span>
            ) : (
              valeur
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}
