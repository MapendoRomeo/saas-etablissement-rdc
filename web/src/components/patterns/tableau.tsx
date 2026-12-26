"use client";

/**
 * Tableau de consultation (direction artistique § 8.1 et 8.5) : posé sur le
 * fond, en-tête collant sous la barre d'outils. Des séparateurs, ou des fonds
 * alternés à partir de huit colonnes ; jamais les deux. Sous 768 px, chaque
 * ligne devient une ligne de liste, jamais une carte.
 *
 * À l'étroit, une colonne ne se cache que si la ligne mène à une fiche, qui la
 * donne aussi. Sans fiche, rien ne disparaît : le téléphone l'écrit en petit.
 *
 * Pour une liste paginée par le serveur, voir `TableauListe`.
 */

import * as React from "react";
import Link from "next/link";
import { ArrowDown, ArrowUp, ArrowUpDown, ChevronRight } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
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
  /** La fiche la donne : cachée entre 768 et 1023 px. Sans fiche, elle reste. */
  secondaire?: boolean;
  /**
   * Place sous 768 px. Par défaut, la première colonne est le titre et les
   * autres le détail ; `valeur` se place à droite (montant, statut).
   * `precision` s'écrit en petit, « Libellé : valeur » : un nombre ou un nom
   * seul ne dirait rien. `masquee` se lit dans la fiche ; sans fiche, c'est une
   * précision.
   */
  mobile?: "titre" | "detail" | "valeur" | "precision" | "masquee";
  className?: string;
};

/**
 * À poser sur le tableau quand le titre de ses lignes porte une pastille : au
 * téléphone, ce qui suit s'aligne sur le nom, pas sous la pastille.
 */
export const SOUS_LE_NOM =
  "max-md:[&_li>div:first-child>div:not(:first-child)]:pl-12";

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

/** Une case vide ou un tiret : au téléphone, rien à écrire. */
function sansContenu(contenu: React.ReactNode): boolean {
  return contenu == null || contenu === false || contenu === "" || contenu === "—";
}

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

/**
 * Sous 768 px, il n'y a plus d'en-têtes : le même tri se choisit dans un menu. Une
 * liste sans tableau s'en sert à toutes les largeurs (`className`).
 */
export function MenuTri({
  colonnes,
  tri,
  surTri,
  className,
}: {
  colonnes: readonly { cle: string; titre: string; triable?: boolean }[];
  tri?: TriTableau | null;
  surTri?: (cle: string) => void;
  className?: string;
}) {
  const triables = colonnes.filter(({ triable }) => triable);
  if (!surTri || triables.length === 0) return null;
  const active = triables.find(({ cle }) => cle === tri?.cle);
  const Fleche = tri?.sens === "desc" ? ArrowDown : ArrowUp;
  const sens = tri?.sens === "desc" ? "décroissant" : "croissant";
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label={active ? `Trié par : ${active.titre}, ${sens}` : undefined}
        className={cn(
          "mb-1 inline-flex min-h-11 max-w-full items-center gap-1.5 rounded-full bg-survol pr-3.5 pl-4 text-small font-medium hover:bg-selection md:hidden",
          className,
        )}
      >
        {active ? `Trié par : ${active.titre}` : "Trier"}
        {active ? (
          <Fleche aria-hidden="true" className="size-4" />
        ) : (
          <ArrowUpDown aria-hidden="true" className="size-4" />
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        {triables.map((colonne) => (
          <DropdownMenuItem
            key={colonne.cle}
            aria-label={
              colonne === active ? `${colonne.titre}, ${sens}` : undefined
            }
            onSelect={() => surTri(colonne.cle)}
          >
            {colonne.titre}
            {colonne === active ? (
              <Fleche aria-hidden="true" className="ml-auto" />
            ) : null}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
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
  const cachee = (colonne: Colonne<T>) =>
    href && colonne.secondaire ? "hidden lg:table-cell" : undefined;
  const parPlace = (place: NonNullable<Colonne<T>["mobile"]>) =>
    colonnes.filter((colonne, index) => {
      const voulue = colonne.mobile ?? (index === 0 ? "titre" : "detail");
      return (voulue === "masquee" && !href ? "precision" : voulue) === place;
    });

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
                  cachee(colonne),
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
                      cachee(colonne),
                      colonne.className,
                    )}
                  >
                    {index === 0 && href ? (
                      // Le lien couvre la ligne ; un seul arrêt au clavier. En bloc :
                      // en ligne, autour d'une pastille et d'un nom, le navigateur
                      // ne peint pas son contour de focus.
                      <Link
                        href={href(ligne)}
                        className="block font-semibold text-texte-1 after:absolute after:inset-0 after:rounded-lg"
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
                      cachee(colonne),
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

      <MenuTri colonnes={colonnes} tri={tri} surTri={surTri} />
      <ul aria-label={legende} className="flex flex-col md:hidden">
        {lignes.map((ligne) => {
          const titre = parPlace("titre").map((c) => (
            <React.Fragment key={c.cle}>{c.rendu(ligne)}</React.Fragment>
          ));
          const remplies = (place: "detail" | "precision") =>
            parPlace(place)
              .map(({ cle: id, titre: libelle, rendu }) => ({
                id,
                libelle,
                contenu: rendu(ligne),
              }))
              .filter(({ contenu }) => !sansContenu(contenu));
          const details = remplies("detail");
          const precisions = remplies("precision");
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
                      className="block after:absolute after:inset-0"
                    >
                      {titre}
                    </Link>
                  ) : (
                    titre
                  )}
                </div>
                {details.length > 0 ? (
                  <div className="flex flex-wrap items-center gap-x-1.5 text-small text-texte-2">
                    {details.map(({ id, libelle, contenu }, index) => (
                      <React.Fragment key={id}>
                        {index > 0 ? <span aria-hidden="true">·</span> : null}
                        <span>
                          <span className="sr-only">{libelle} : </span>
                          {contenu}
                        </span>
                      </React.Fragment>
                    ))}
                  </div>
                ) : null}
                {precisions.length > 0 ? (
                  <div className="flex flex-wrap gap-x-3 text-caption text-texte-2">
                    {precisions.map(({ id, libelle, contenu }) => (
                      <span key={id} className="flex max-w-full gap-x-1">
                        <span className="shrink-0">{libelle} : </span>
                        <span className="min-w-0 break-words">{contenu}</span>
                      </span>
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
        {totaux.map((ligneTotal) => {
          const sommes = colonnes.filter(({ cle: id }) => ligneTotal.cellules[id]);
          return (
            <li
              key={ligneTotal.libelle}
              className="flex min-h-12 items-center justify-between gap-3 rounded-lg bg-structure px-3 py-2 text-small font-semibold"
            >
              <span>{ligneTotal.libelle}</span>
              <span className="flex flex-col items-end text-right tabular">
                {sommes.map((colonne) => (
                  <span key={colonne.cle}>
                    {/* Seule, une somme se comprend ; à plusieurs, chacune se nomme. */}
                    <span
                      className={
                        sommes.length > 1 ? "font-normal text-texte-2" : "sr-only"
                      }
                    >
                      {colonne.titre} :{" "}
                    </span>
                    {ligneTotal.cellules[colonne.cle]}
                  </span>
                ))}
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
