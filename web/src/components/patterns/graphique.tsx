"use client";

import * as React from "react";
import { cn } from "@/lib/utils";

export type SerieGraphique = { cle: string; libelle: string };

export type PointGraphique = {
  libelle: string;
  /** Une valeur par série ; `null` : aucune donnée, jamais zéro. */
  valeurs: Record<string, number | null>;
};

export type GraphiqueProps = {
  /** La conclusion chiffrée, ex. « 91 % de présence en novembre ». */
  titre: string;
  /** Période et base de calcul. */
  contexte: string;
  /** Colonnes pour une évolution, barres pour comparer des catégories. */
  forme: "colonnes" | "barres";
  points: readonly PointGraphique[];
  /** Deux au plus ; la seconde sert de comparaison. */
  series: readonly [SerieGraphique, SerieGraphique?];
  format: (valeur: number) => string;
  /** Haut de l'échelle, ex. 100 pour un pourcentage. */
  maximum?: number;
  className?: string;
};

/* La première série prend la couleur du cahier ouvert ; la valeur lue, l'encre.
 * La série de comparaison est hachurée : elle se distingue sans la couleur. */
const TEINTES = ["bg-toile", "hachure text-encre-toile/45"] as const;
const TEINTES_LUES = ["bg-encre", "hachure text-encre"] as const;
/** Décalage entre deux colonnes qui poussent. */
const DECALAGE_MS = 30;

/** Arrondit au-dessus vers 1, 2, 2,5 ou 5 × 10ⁿ : des repères ronds. */
export function echelleRonde(maximum: number): number {
  if (maximum <= 0) return 1;
  const puissance = 10 ** Math.floor(Math.log10(maximum));
  const ratio = maximum / puissance;
  return ([1, 2, 2.5, 5, 10].find((pas) => ratio <= pas) ?? 10) * puissance;
}

/** La bulle reste dans le cadre aux deux bouts du graphique. */
function placeBulle(index: number, total: number): string {
  if (total > 4 && index >= total - 2) return "right-0";
  if (total > 4 && index <= 1) return "left-0";
  return "left-1/2 -translate-x-1/2";
}

/**
 * Graphique simple et accessible : le titre dit la conclusion. Les colonnes
 * montrent d'emblée la valeur la plus récente ; les autres s'affichent au
 * survol, au toucher ou aux flèches, et se lisent toutes dans « Voir les
 * données ».
 */
export function Graphique({
  titre,
  contexte,
  forme,
  points,
  series,
  format,
  maximum,
  className,
}: GraphiqueProps) {
  const idTitre = React.useId();
  const [choisi, setChoisi] = React.useState<number | null>(null);
  const presentes = series.filter((s): s is SerieGraphique => s !== undefined);
  const plafond =
    maximum ??
    echelleRonde(
      Math.max(
        0,
        ...points.flatMap((p) => presentes.map((s) => p.valeurs[s.cle] ?? 0)),
      ),
    );
  const part = (valeur: number | null | undefined) =>
    `${Math.min(100, Math.max(0, ((valeur ?? 0) / plafond) * 100))}%`;
  const texte = (valeur: number | null | undefined) =>
    valeur === null || valeur === undefined ? "—" : format(valeur);
  const point = choisi === null ? null : points[choisi];
  const premiere = presentes[0]!.cle;
  // Une évolution se lit depuis sa fin ; une comparaison n'a pas de « dernier ».
  const lu =
    choisi ??
    (forme === "colonnes"
      ? points.findLastIndex((p) => typeof p.valeurs[premiere] === "number")
      : -1);
  // Au téléphone, six colonnes ne laissent plus la place d'écrire une date sous
  // chacune : un libellé sur deux, moins encore sur une longue période.
  const pasLibelles =
    points.length < 6 ? 1 : Math.max(2, Math.ceil(points.length / 6));

  function clavier(evenement: React.KeyboardEvent) {
    const pas =
      evenement.key === "ArrowRight" || evenement.key === "ArrowDown"
        ? 1
        : evenement.key === "ArrowLeft" || evenement.key === "ArrowUp"
          ? -1
          : 0;
    if (pas === 0) return;
    evenement.preventDefault();
    setChoisi((actuel) =>
      Math.min(points.length - 1, Math.max(0, (actuel ?? -1) + pas)),
    );
  }

  return (
    <figure
      aria-labelledby={idTitre}
      className={cn("flex flex-col gap-3", className)}
    >
      <figcaption className="flex flex-col gap-0.5">
        <span id={idTitre} className="text-title font-semibold">
          {titre}
        </span>
        <span className="text-small text-texte-2">{contexte}</span>
      </figcaption>

      {presentes.length > 1 ? (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-small text-texte-2">
          {presentes.map((serie, rang) => (
            <span key={serie.cle} className="inline-flex items-center gap-2">
              <span
                aria-hidden="true"
                className={cn("size-3.5 rounded-[5px]", TEINTES[rang])}
              />
              {serie.libelle}
            </span>
          ))}
        </div>
      ) : null}

      <div
        role="group"
        aria-label="Valeurs, à parcourir avec les flèches"
        tabIndex={0}
        onKeyDown={clavier}
        onFocus={() => setChoisi((actuel) => actuel ?? 0)}
        onBlur={() => setChoisi(null)}
        onMouseLeave={() => setChoisi(null)}
        className="rounded-md"
      >
        <p aria-live="polite" className="sr-only">
          {point
            ? `${point.libelle} : ${presentes
                .map((s) => `${s.libelle} ${texte(point.valeurs[s.cle])}`)
                .join(", ")}`
            : ""}
        </p>
        {forme === "colonnes" ? (
          // En haut, la place de la bulle au-dessus d'une colonne pleine.
          <div aria-hidden="true" className="flex gap-3 pt-10">
            <div className="flex h-48 flex-col justify-between text-right text-micro text-texte-3 tabular">
              {[1, 0.5, 0].map((repere) => (
                <span key={repere} className="-my-2">
                  {format(plafond * repere)}
                </span>
              ))}
            </div>
            <div className="min-w-0 flex-1">
              <div className="relative flex h-48 items-stretch">
                {[0, 50, 100].map((repere) => (
                  <span
                    key={repere}
                    style={{ bottom: `${repere}%` }}
                    className="absolute inset-x-0 h-px bg-separateur"
                  />
                ))}
                {points.map((element, index) => (
                  <div
                    key={element.libelle}
                    onMouseEnter={() => setChoisi(index)}
                    onClick={() => setChoisi(index)}
                    className="relative flex min-w-0 flex-1 items-end justify-center gap-0.5 px-0.5 md:gap-1 md:px-1"
                  >
                    {presentes.map((serie, rang) => (
                      <span
                        key={serie.cle}
                        style={{
                          height: part(element.valeurs[serie.cle]),
                          animationDelay: `${index * DECALAGE_MS}ms`,
                        }}
                        className={cn(
                          "w-full max-w-11 origin-bottom animate-pousse rounded-t-[10px] transition-colors duration-150",
                          (index === lu ? TEINTES_LUES : TEINTES)[rang],
                        )}
                      />
                    ))}
                    {index === lu ? (
                      <span
                        style={{
                          bottom: `calc(${part(
                            Math.max(
                              ...presentes.map(
                                (s) => element.valeurs[s.cle] ?? 0,
                              ),
                            ),
                          )} + 8px)`,
                        }}
                        className={cn(
                          "pointer-events-none absolute z-1 rounded-full bg-encre px-2.5 py-1 text-micro font-semibold whitespace-nowrap text-sur-encre tabular",
                          placeBulle(index, points.length),
                        )}
                      >
                        {presentes
                          .map((s) => texte(element.valeurs[s.cle]))
                          .join(" · ")}
                      </span>
                    ) : null}
                  </div>
                ))}
              </div>
              <div className="flex pt-2 text-micro text-texte-2">
                {points.map((element, index) => (
                  <span
                    key={element.libelle}
                    className="flex min-w-0 flex-1 justify-center"
                  >
                    <span
                      className={cn(
                        "whitespace-nowrap min-[640px]:truncate min-[640px]:px-0.5",
                        index % pasLibelles > 0 && "max-[640px]:hidden",
                        index === lu && "font-semibold text-texte-1",
                      )}
                    >
                      {element.libelle}
                    </span>
                  </span>
                ))}
              </div>
            </div>
          </div>
        ) : (
          <div
            aria-hidden="true"
            className="grid grid-cols-[minmax(5rem,auto)_1fr] items-center gap-x-4"
          >
            {points.map((element, index) => (
              <div
                key={element.libelle}
                onMouseEnter={() => setChoisi(index)}
                onClick={() => setChoisi(index)}
                className="col-span-2 grid min-h-11 grid-cols-subgrid items-center"
              >
                <span
                  className={cn(
                    "truncate text-small",
                    index === lu
                      ? "font-semibold text-texte-1"
                      : "text-texte-2",
                  )}
                >
                  {element.libelle}
                </span>
                <span className="flex flex-col gap-1">
                  {presentes.map((serie, rang) => (
                    <span
                      key={serie.cle}
                      className="flex items-center gap-2 text-caption"
                    >
                      <span
                        style={{
                          width: `calc((100% - 7rem) * ${
                            Number.parseFloat(
                              part(element.valeurs[serie.cle]),
                            ) / 100
                          })`,
                          animationDelay: `${index * DECALAGE_MS}ms`,
                        }}
                        className={cn(
                          "shrink-0 origin-left animate-avance rounded-full transition-colors duration-150",
                          presentes.length > 1 ? "h-3" : "h-5",
                          (index === lu ? TEINTES_LUES : TEINTES)[rang],
                        )}
                      />
                      <span
                        className={cn(
                          "whitespace-nowrap tabular",
                          rang === 0 && "font-semibold",
                        )}
                      >
                        {texte(element.valeurs[serie.cle])}
                      </span>
                    </span>
                  ))}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      <details className="text-small">
        <summary className="w-fit cursor-pointer rounded-sm py-3 font-medium text-action hover:underline md:py-1">
          Voir les données
        </summary>
        <table className="mt-2 w-full max-w-2xl border-collapse">
          <caption className="sr-only">{titre}</caption>
          <thead>
            <tr className="border-b border-separateur text-left text-micro font-semibold text-texte-2">
              <th scope="col" className="h-9 pr-4">
                <span className="sr-only">Catégorie</span>
              </th>
              {presentes.map((serie) => (
                <th key={serie.cle} scope="col" className="pr-4 text-right">
                  {serie.libelle}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {points.map((element) => (
              <tr
                key={element.libelle}
                className="border-b border-separateur last:border-b-0"
              >
                <th scope="row" className="h-9 pr-4 text-left font-normal">
                  {element.libelle}
                </th>
                {presentes.map((serie) => (
                  <td key={serie.cle} className="pr-4 text-right tabular">
                    {texte(element.valeurs[serie.cle])}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </figure>
  );
}
