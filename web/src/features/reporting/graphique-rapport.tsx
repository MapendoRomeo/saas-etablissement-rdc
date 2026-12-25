"use client";

/**
 * Graphique d'une seule série, à lire d'un coup d'œil : le titre dit la
 * conclusion, le point qui compte est à l'encre, les autres en teinte douce.
 * Chaque colonne porte sa valeur, donc ni échelle ni quadrillage. Les colonnes
 * poussent une fois, à l'ouverture.
 */

import * as React from "react";
import type { Aplat } from "@/components/patterns/aplats";
import { decouperChiffre } from "@/components/patterns/grand-chiffre";
import type { DessinGraphique } from "@/features/reporting/affichage";
import { cn } from "@/lib/utils";

const TEINTES: Partial<Record<Aplat, string>> = {
  menthe: "bg-menthe",
  beurre: "bg-beurre",
  lilas: "bg-lilas",
  ciel: "bg-ciel",
};

/** Au-delà, les valeurs se chevaucheraient : seule celle du point choisi reste. */
const VALEURS_VISIBLES = 10;

export function GraphiqueRapport({
  dessin,
  className,
}: {
  dessin: DessinGraphique;
  className?: string;
}) {
  const { titre, contexte, forme, points, serie, format, aplat } = dessin;
  const idTitre = React.useId();
  const [choisi, setChoisi] = React.useState<number | null>(null);
  const valeurs = points.map((point) => point.valeurs.valeur);
  const sommet = dessin.maximum ?? Math.max(1, ...valeurs.map((v) => v ?? 0));
  const part = (valeur: number | null) =>
    Math.min(1, Math.max(0, (valeur ?? 0) / sommet));
  const texte = (valeur: number | null) =>
    valeur === null ? "—" : format(valeur);
  const plusHaut = valeurs.indexOf(Math.max(...valeurs.map((v) => v ?? 0)));
  // À l'encre : le point choisi, sinon le dernier, ou le plus grand à comparer.
  const repere =
    choisi ??
    (forme === "colonnes"
      ? points.length - 1
      : plusHaut));
  const point = choisi === null ? null : points[choisi];
  const teinte = TEINTES[aplat] ?? "bg-toile";
  const nombreux = points.length > VALEURS_VISIBLES;
  // « 1 250,50 USD » à l'encre, « encaissés en 8 semaines » en gris.
  const [, sujet = titre, suite = ""] =
    /^(.+?(?:USD|CDF|%|bulletins?))\s(.*)$/u.exec(titre) ?? [];

  function clavier(evenement: React.KeyboardEvent) {
    const pas =
      { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[
        evenement.key
      ] ?? 0;
    if (pas === 0) return;
    evenement.preventDefault();
    setChoisi((actuel) =>
      Math.min(points.length - 1, Math.max(0, (actuel ?? repere) + pas)),
    );
  }

  return (
    <figure
      aria-labelledby={idTitre}
      className={cn("flex min-w-0 flex-col gap-5", className)}
    >
      <figcaption className="flex flex-col gap-1">
        <span id={idTitre} className="text-title font-semibold tabular">
          {sujet}
          {suite ? " " : null}
          {suite ? (
            <span className="font-medium text-texte-3">{suite}</span>
          ) : null}
        </span>
        <span className="text-caption text-texte-2">{contexte}</span>
      </figcaption>

      <div
        role="group"
        aria-label="Valeurs, à parcourir avec les flèches"
        tabIndex={0}
        onKeyDown={clavier}
        onBlur={() => setChoisi(null)}
        onMouseLeave={() => setChoisi(null)}
        className="rounded-lg"
      >
        <p aria-live="polite" className="sr-only">
          {point
            ? `${point.libelle} : ${serie} ${texte(point.valeurs.valeur)}`
            : ""}
        </p>
        {forme === "colonnes" ? (
          <div aria-hidden="true" className="flex h-60 items-stretch gap-1.5 md:gap-2.5">
            {points.map((element, rang) => {
              const [nombre] = decouperChiffre(texte(element.valeurs.valeur));
              const actif = rang === repere;
              // Le sommet garde sa valeur s'il ne touche pas celle du repère.
              const lisible =
                actif || (rang === plusHaut && Math.abs(rang - repere) > 1);
              return (
                <div
                  key={`${element.libelle}-${rang}`}
                  onMouseEnter={() => setChoisi(rang)}
                  onClick={() => setChoisi(rang)}
                  className="flex max-w-36 min-w-0 flex-1 flex-col items-center gap-2"
                >
                  <span className="flex min-h-0 w-full flex-1 flex-col items-center justify-end gap-1.5">
                    <span
                      className={cn(
                        "text-caption whitespace-nowrap tabular",
                        actif ? "font-semibold text-texte-1" : "text-texte-2",
                        nombreux && !lisible && "invisible",
                        // Au téléphone, deux valeurs au plus ont la place.
                        !lisible && "max-md:invisible",
                      )}
                    >
                      {nombre}
                    </span>
                    <span
                      style={{
                        height: `calc((100% - 1.75rem) * ${part(element.valeurs.valeur)})`,
                        animationDelay: `${rang * 35}ms`,
                      }}
                      className={cn(
                        "min-h-1 w-full max-w-28 origin-bottom animate-pousse rounded-md transition-colors duration-150",
                        // Rien ce jour-là : un simple trait, pas une petite somme.
                        !element.valeurs.valeur
                          ? "bg-separateur"
                          : actif
                            ? "bg-encre"
                            : teinte,
                      )}
                    />
                  </span>
                  <span
                    className={cn(
                      "text-micro whitespace-nowrap",
                      actif ? "font-semibold text-texte-1" : "text-texte-2",
                      points.length > 6 &&
                        (points.length - 1 - rang) % 2 > 0 &&
                        "max-md:invisible",
                    )}
                  >
                    {element.libelle}
                  </span>
                </div>
              );
            })}
          </div>
        ) : (
          <div
            aria-hidden="true"
            className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2"
          >
            {points.map((element, rang) => (
              <div
                key={element.libelle}
                onMouseEnter={() => setChoisi(rang)}
                onClick={() => setChoisi(rang)}
                className="col-span-2 grid grid-cols-subgrid items-center"
              >
                <span
                  className={cn(
                    "text-small",
                    rang === repere ? "font-semibold" : "text-texte-2",
                  )}
                >
                  {element.libelle}
                </span>
                <span className="flex items-center gap-2.5">
                  <span
                    style={{
                      width: `calc((100% - 4rem) * ${part(element.valeurs.valeur)})`,
                      animationDelay: `${rang * 35}ms`,
                    }}
                    className={cn(
                      "h-8 min-w-1.5 shrink-0 origin-left animate-avance rounded-sm transition-colors duration-150",
                      rang === repere ? "bg-encre" : teinte,
                    )}
                  />
                  <span className="text-small font-semibold tabular">
                    {texte(element.valeurs.valeur)}
                  </span>
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      <details className="text-small">
        <summary className="w-fit cursor-pointer rounded-sm py-3 text-action hover:underline md:py-1">
          Voir les données
        </summary>
        <table className="mt-2 w-full max-w-md">
          <caption className="sr-only">{titre}</caption>
          <thead className="sr-only">
            <tr>
              <th scope="col">Catégorie</th>
              <th scope="col">{serie}</th>
            </tr>
          </thead>
          <tbody>
            {points.map((element, rang) => (
              <tr
                key={`${element.libelle}-${rang}`}
                className="border-b border-separateur last:border-b-0"
              >
                <th scope="row" className="h-9 pr-4 text-left font-normal">
                  {element.libelle}
                </th>
                <td className="text-right font-medium tabular">
                  {texte(element.valeurs.valeur)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </figure>
  );
}

/** Sens exact de chaque terme, à portée de clic sans charger la page. */
export function Definitions({
  titre,
  elements,
}: {
  titre: string;
  elements: readonly { term: string; text: string }[];
}) {
  if (elements.length === 0) return null;
  return (
    <details className="max-w-texte text-small">
      <summary className="w-fit cursor-pointer rounded-sm py-1 text-texte-2 hover:text-texte-1 hover:underline">
        {titre}
      </summary>
      <dl className="mt-3 flex flex-col gap-3">
        {elements.map(({ term, text }) => (
          <div key={term}>
            <dt className="font-semibold">{term}</dt>
            <dd className="text-texte-2">{text}</dd>
          </div>
        ))}
      </dl>
    </details>
  );
}
