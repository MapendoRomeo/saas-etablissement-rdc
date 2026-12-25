"use client";

import * as React from "react";
import { SectionPage } from "@/components/patterns/page";
import {
  Tableau,
  type Colonne,
  type TotalTableau,
} from "@/components/patterns/tableau";
import {
  dessinerTableau,
  estNumerique,
  formatValeur,
} from "@/features/reporting/affichage";
import { GraphiqueRapport } from "@/features/reporting/graphique-rapport";
import { lienSur } from "@/features/reporting/liens";
import type {
  ColonneRapport,
  LigneRapport,
  TableauDeRapport,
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

export function TableauRapport({ tableau }: { tableau: TableauDeRapport }) {
  const valeurMobile = colonneMobile(tableau.columns);
  const colonnes: Colonne<LigneRapport>[] = tableau.columns.map(
    ({ key, label, type }, rang) => ({
      cle: key,
      titre: label,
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
            lignes={tableau.rows}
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
    </SectionPage>
  );
}
