"use client";

import * as React from "react";
import { SectionPage } from "@/components/patterns/page";
import {
  Tableau,
  type Colonne,
  type TotalTableau,
} from "@/components/patterns/tableau";
import { useTriLocal } from "@/components/patterns/tri-local";
import { Button } from "@/components/ui/button";
import {
  dessinerTableau,
  estNumerique,
  formatValeur,
  pluriel,
} from "@/features/reporting/affichage";
import { GraphiqueRapport } from "@/features/reporting/graphique-rapport";
import { lienSur } from "@/features/reporting/liens";
import type {
  ColonneRapport,
  LigneRapport,
  NatureColonne,
  TableauDeRapport,
  ValeurRapport,
} from "@/features/reporting/types";
import { cn } from "@/lib/utils";

/** Dès dix colonnes, le tableau se serre, puis défile seul : jamais la page. */
const COLONNES_LARGES = 10;

/** Colonne lue en premier sur un téléphone, à droite de la ligne. */
const VALEURS_MOBILES = [
  "total",
  "rate",
  "average",
  "percentage",
  "collected",
  "net",
  "balance",
  "weekly_hours",
  "count",
  "end_date",
  "difference",
  "discounted",
];

function colonneMobile(colonnes: readonly ColonneRapport[]): string | null {
  return (
    VALEURS_MOBILES.find((cle) => colonnes.some(({ key }) => key === cle)) ??
    null
  );
}

/** Une ligne de total par devise : elles ne s'additionnent pas. */
function totauxDe(tableau: TableauDeRapport): TotalTableau[] {
  const [premiere, ...autres] = tableau.columns;
  if (!premiere) return [];
  return tableau.totals.map((ligne) => ({
    libelle: formatValeur(ligne.values[premiere.key], "text"),
    cellules: Object.fromEntries(
      autres
        // Une colonne sans total reste vide : un tiret ferait croire à un zéro.
        .filter(({ key }) => (ligne.values[key] ?? null) !== null)
        .map(({ key, type }) => [key, formatValeur(ligne.values[key], type)]),
    ),
  }));
}

/** Au-delà de tout montant d'une école : un franc ne se range jamais entre deux dollars. */
const RANG_DES_FRANCS = 1e13;

/** Ce qui se compare dans une cellule ; deux devises se suivent sans se mêler. */
function comparable(
  valeur: ValeurRapport | undefined,
  nature: NatureColonne,
): string | number | null {
  if (valeur === null || valeur === undefined) return null;
  if (typeof valeur === "object") {
    const { amount_minor, currency } = valeur;
    return currency === "CDF" ? RANG_DES_FRANCS + amount_minor : amount_minor;
  }
  return estNumerique(nature) ? Number(valeur) : valeur;
}

/** Une longue liste se lit page par page ; son export, lui, reste entier. */
function Pages({
  de: { page, page_size, total },
  titre,
  surPage,
}: {
  de: NonNullable<TableauDeRapport["page"]>;
  titre: string;
  surPage: (page: number) => void;
}) {
  const pages = Math.ceil(total / page_size);
  if (pages <= 1 && page <= pages) return null;
  return (
    <nav
      aria-label={`Pagination : ${titre}`}
      className="flex flex-wrap items-center justify-end gap-3 pt-3"
    >
      <span role="status" className="text-small text-texte-2 tabular">
        Page {page} sur {pages} · {pluriel(total, "ligne", "lignes")}
      </span>
      <Button
        variant="secondary"
        disabled={page <= 1}
        onClick={() => surPage(Math.min(page - 1, pages))}
      >
        Précédent
      </Button>
      <Button
        variant="secondary"
        disabled={page >= pages}
        onClick={() => surPage(page + 1)}
      >
        Suivant
      </Button>
    </nav>
  );
}

export function TableauRapport({
  tableau,
  surPage,
}: {
  tableau: TableauDeRapport;
  surPage: (parametre: string, page: number) => void;
}) {
  const valeurs = React.useMemo(
    () =>
      Object.fromEntries(
        tableau.columns.map(({ key, type }) => [
          key,
          (ligne: LigneRapport) => comparable(ligne.values[key], type),
        ]),
      ),
    [tableau.columns],
  );
  const { lignes, tri, surTri } = useTriLocal(tableau.rows, valeurs);
  // Trier une page seule ferait croire que toute la liste l'est ; une liste qui
  // tient sur sa page est entière.
  const entier = (tableau.page?.total ?? 0) <= tableau.rows.length;
  const triable = entier && tableau.rows.length > 1;
  const valeurMobile = colonneMobile(tableau.columns);
  const colonnes: Colonne<LigneRapport>[] = tableau.columns.map(
    ({ key, label, type }, rang) => ({
      cle: key,
      titre: label,
      triable,
      alignement: estNumerique(type) ? "droite" : "gauche",
      mobile:
        rang === 0 ? "titre" : key === valeurMobile ? "valeur" : "detail",
      rendu: (ligne) => {
        const texte = formatValeur(ligne.values[key], type);
        // Sur téléphone, l'en-tête a disparu : un nombre seul ne dit rien.
        return rang > 0 && key !== valeurMobile && estNumerique(type) ? (
          <>
            <span className="md:hidden">{label} </span>
            {texte}
          </>
        ) : (
          texte
        );
      },
    }),
  );
  const dessin = dessinerTableau(tableau);
  const toutesLiees =
    tableau.rows.length > 0 && tableau.rows.every(({ href }) => lienSur(href));
  return (
    <SectionPage titre={tableau.title}>
      {dessin ? (
        <GraphiqueRapport dessin={dessin} className="max-w-3xl pt-1 pb-5" />
      ) : null}
      {tableau.rows.length === 0 ? (
        <p className="text-small text-texte-2">
          Aucune donnée avec ces filtres.
        </p>
      ) : (
        <div
          className={cn(
            tableau.columns.length >= COLONNES_LARGES &&
              "overflow-x-auto md:-mx-3 md:px-3 md:[&_:is(td,th):not(:first-child,:last-child)]:px-2 md:[&_td]:whitespace-nowrap md:[&_th]:static",
            // Deux totaux, un par devise, ne se touchent pas.
            "md:[&_tfoot_td]:border-t-3 md:[&_tfoot_td]:border-fond",
          )}
        >
          <Tableau
            legende={tableau.title}
            dense
            lignes={triable ? lignes : tableau.rows}
            tri={triable ? tri : null}
            surTri={surTri}
            // Toutes les colonnes : un même cycle de paie a une ligne par devise.
            cle={(ligne) =>
              `${ligne.href ?? ""}|${tableau.columns
                .map(({ key, type }) => formatValeur(ligne.values[key], type))
                .join("|")}`
            }
            colonnes={colonnes}
            href={toutesLiees ? (ligne) => lienSur(ligne.href)! : undefined}
            total={totauxDe(tableau)}
          />
        </div>
      )}
      {tableau.page ? (
        <Pages
          de={tableau.page}
          titre={tableau.title}
          surPage={surPage.bind(null, tableau.page.parameter)}
        />
      ) : null}
    </SectionPage>
  );
}
