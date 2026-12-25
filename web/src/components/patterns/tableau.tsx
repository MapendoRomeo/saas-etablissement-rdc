"use client";

/**
 * Tableau de consultation (direction artistique § 8.1 et 8.5) : posé sur le
 * fond, en-tête collant sous la barre d'outils. Des séparateurs, ou des fonds
 * alternés à partir de huit colonnes ; jamais les deux. Sous 768 px, chaque
 * ligne devient une ligne de liste, jamais une carte.
 *
 * Pour une liste paginée par le serveur, voir `TableauListe`.
 */

import * as React from "react";
import Link from "next/link";
import { ArrowDown, ArrowUp, ChevronRight } from "lucide-react";
import { cn } from "@/lib/utils";

/** À partir de là, l'œil perd la ligne entre deux séparateurs. */
const COLONNES_ALTERNANCE = 8;

export type Colonne<T> = {
  /** Identifiant ; sert aussi de champ de tri envoyé à l'API. */
  cle: string;
  titre: string;
  rendu: (ligne: T) => React.ReactNode;
  /** `droite` pour les nombres et montants. */
  alignement?: "gauche" | "droite";
  triable?: boolean;
  /** Masquée entre 768 et 1023 px, pour garder les colonnes utiles. */
  secondaire?: boolean;
  /**
   * Place sous 768 px. Par défaut, la première colonne est le titre et les
   * autres le détail ; `valeur` se place à droite (montant, statut).
   */
  mobile?: "titre" | "detail" | "valeur" | "masquee";
  className?: string;
};

export type TriTableau = { cle: string; sens: "asc" | "desc" };

export type TotalTableau = {
  /** « Total de la page », « Total général »… */
  libelle: string;
  /** Une cellule par clé de colonne. */
  cellules: Record<string, React.ReactNode>;
};

export type TableauProps<T> = {
  /** Décrit le tableau aux lecteurs d'écran. */
  legende: string;
  colonnes: readonly Colonne<T>[];
  lignes: readonly T[];
  cle: (ligne: T) => string;
  /** Fiche ouverte par la ligne ; la première colonne devient un lien. */
  href?: (ligne: T) => string;
  /** Commandes de fin de ligne, en général un menu « … ». */
  actions?: (ligne: T) => React.ReactNode;
  tri?: TriTableau | null;
  surTri?: (cle: string) => void;
  /** Lignes de 36 px, pour un tableau dense (paie, journal de caisse). */
  dense?: boolean;
  /** Une ligne de total, ou une par devise. */
  total?: TotalTableau | readonly TotalTableau[];
  className?: string;
};

function TitreColonne<T>({
  colonne,
  tri,
  surTri,
}: {
  colonne: Colonne<T>;
  tri: TriTableau | null | undefined;
  surTri: TableauProps<T>["surTri"];
}) {
  if (!colonne.triable || !surTri) return colonne.titre;
  const actif = tri?.cle === colonne.cle;
  const Fleche = tri?.sens === "desc" ? ArrowDown : ArrowUp;
  return (
    <button
      type="button"
      onClick={() => surTri(colonne.cle)}
      className={cn(
        "-mx-1 inline-flex items-center gap-1 rounded-sm px-1 py-0.5 hover:text-texte-1",
        actif && "text-texte-1",
        colonne.alignement === "droite" && "flex-row-reverse",
      )}
    >
      {colonne.titre}
      <Fleche
        aria-hidden="true"
        className={cn("size-3.5", actif ? "" : "invisible")}
      />
    </button>
  );
}

export function Tableau<T>({
  legende,
  colonnes,
  lignes,
  cle,
  href,
  actions,
  tri,
  surTri,
  dense = false,
  total,
  className,
}: TableauProps<T>) {
  const hauteur = dense ? "h-10" : "h-13";
  const alternance = colonnes.length >= COLONNES_ALTERNANCE;
  const totaux: readonly TotalTableau[] =
    total === undefined ? [] : "libelle" in total ? [total] : total;
  const parPlace = (place: NonNullable<Colonne<T>["mobile"]>) =>
    colonnes.filter(
      (colonne, index) =>
        (colonne.mobile ?? (index === 0 ? "titre" : "detail")) === place,
    );

  return (
    <div data-slot="tableau" className={className}>
      {/* La table déborde de 12 px de chaque côté : le texte reste aligné sur le
          titre, et la ligne survolée a des coins ronds. */}
      <table className="-mx-3 hidden w-[calc(100%+1.5rem)] border-separate border-spacing-0 text-small md:table">
        <caption className="sr-only">{legende}</caption>
        <thead>
          <tr>
            {colonnes.map((colonne) => (
              <th
                key={colonne.cle}
                scope="col"
                aria-sort={
                  tri?.cle === colonne.cle
                    ? tri.sens === "asc"
                      ? "ascending"
                      : "descending"
                    : undefined
                }
                className={cn(
                  "sticky top-13 z-10 h-10 border-b border-separateur bg-fond px-3 text-left text-caption font-medium whitespace-nowrap text-texte-2",
                  colonne.alignement === "droite" && "text-right",
                  colonne.secondaire && "hidden lg:table-cell",
                  colonne.className,
                )}
              >
                <TitreColonne colonne={colonne} tri={tri} surTri={surTri} />
              </th>
            ))}
            {actions ? (
              <th
                scope="col"
                className="sticky top-13 z-10 h-10 w-14 border-b border-separateur bg-fond"
              >
                <span className="sr-only">Actions</span>
              </th>
            ) : null}
          </tr>
        </thead>
        <tbody>
          {lignes.map((ligne) => (
            <tr
              key={cle(ligne)}
              className={cn(
                "group/ligne",
                alternance
                  ? "even:*:bg-structure"
                  : "not-last:*:border-b *:border-separateur",
                href && "relative hover:*:border-transparent hover:*:bg-survol",
              )}
            >
              {colonnes.map((colonne, index) => {
                const contenu = colonne.rendu(ligne);
                return (
                  <td
                    key={colonne.cle}
                    className={cn(
                      hauteur,
                      "px-3 py-1.5 align-middle transition-colors duration-100",
                      alternance
                        ? "first:rounded-l-lg last:rounded-r-lg"
                        : "group-hover/ligne:first:rounded-l-lg group-hover/ligne:last:rounded-r-lg",
                      colonne.alignement === "droite" &&
                        "text-right whitespace-nowrap tabular",
                      colonne.secondaire && "hidden lg:table-cell",
                      colonne.className,
                    )}
                  >
                    {index === 0 && href ? (
                      // Le lien couvre la ligne ; un seul arrêt au clavier.
                      <Link
                        href={href(ligne)}
                        className="font-semibold text-texte-1 after:absolute after:inset-0 after:rounded-lg"
                      >
                        {contenu}
                      </Link>
                    ) : (
                      contenu
                    )}
                  </td>
                );
              })}
              {actions ? (
                <td
                  className={cn(
                    hauteur,
                    "relative z-1 px-3 text-right transition-colors duration-100 group-hover/ligne:rounded-r-lg",
                  )}
                >
                  {actions(ligne)}
                </td>
              ) : null}
            </tr>
          ))}
        </tbody>
        {totaux.length > 0 ? (
          <tfoot>
            {totaux.map((ligneTotal) => (
              <tr
                key={ligneTotal.libelle}
                className="font-semibold *:bg-structure"
              >
                {colonnes.map((colonne, index) => (
                  <td
                    key={colonne.cle}
                    className={cn(
                      hauteur,
                      "px-3 first:rounded-l-lg last:rounded-r-lg",
                      colonne.alignement === "droite" && "text-right tabular",
                      colonne.secondaire && "hidden lg:table-cell",
                    )}
                  >
                    {index === 0
                      ? ligneTotal.libelle
                      : ligneTotal.cellules[colonne.cle]}
                  </td>
                ))}
                {actions ? <td /> : null}
              </tr>
            ))}
          </tfoot>
        ) : null}
      </table>

      <ul aria-label={legende} className="flex flex-col md:hidden">
        {lignes.map((ligne) => {
          const titre = parPlace("titre").map((c) => (
            <React.Fragment key={c.cle}>{c.rendu(ligne)}</React.Fragment>
          ));
          const details = parPlace("detail");
          const valeurs = parPlace("valeur");
          return (
            <li
              key={cle(ligne)}
              className="relative flex min-h-16 items-center gap-3 border-b border-separateur py-3 last:border-b-0"
            >
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <div className="text-body font-semibold">
                  {href ? (
                    <Link
                      href={href(ligne)}
                      className="after:absolute after:inset-0"
                    >
                      {titre}
                    </Link>
                  ) : (
                    titre
                  )}
                </div>
                {details.length > 0 ? (
                  <div className="flex flex-wrap items-center gap-x-1.5 text-small text-texte-2">
                    {details.map((colonne, index) => (
                      <React.Fragment key={colonne.cle}>
                        {index > 0 ? <span aria-hidden="true">·</span> : null}
                        <span>
                          <span className="sr-only">{colonne.titre} : </span>
                          {colonne.rendu(ligne)}
                        </span>
                      </React.Fragment>
                    ))}
                  </div>
                ) : null}
              </div>
              {valeurs.length > 0 ? (
                <div className="flex shrink-0 flex-col items-end gap-0.5 text-small tabular">
                  {valeurs.map((colonne) => (
                    <span key={colonne.cle}>
                      <span className="sr-only">{colonne.titre} : </span>
                      {colonne.rendu(ligne)}
                    </span>
                  ))}
                </div>
              ) : null}
              {actions ? (
                <div className="relative z-1 shrink-0">{actions(ligne)}</div>
              ) : href ? (
                <ChevronRight
                  aria-hidden="true"
                  className="size-4 shrink-0 text-texte-3"
                />
              ) : null}
            </li>
          );
        })}
        {totaux.map((ligneTotal) => (
          <li
            key={ligneTotal.libelle}
            className="flex min-h-12 items-center justify-between gap-3 rounded-lg bg-structure px-3 text-small font-semibold"
          >
            <span>{ligneTotal.libelle}</span>
            <span className="flex flex-col items-end tabular">
              {colonnes.map((colonne) =>
                ligneTotal.cellules[colonne.cle] ? (
                  <span key={colonne.cle}>
                    <span className="sr-only">{colonne.titre} : </span>
                    {ligneTotal.cellules[colonne.cle]}
                  </span>
                ) : null,
              )}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}
