/**
 * Chiffres de l'accueil : chacun garde la couleur de son sujet. Une part se lit
 * aussi en barre, pleine pour ce qui est fait, hachurée pour ce qui reste.
 */

import * as React from "react";
import type { Aplat } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import {
  ChiffresCles,
  type ChiffreCle,
} from "@/components/patterns/chiffres-cles";
import { decouperChiffre } from "@/components/patterns/grand-chiffre";
import { formatEntier } from "@/features/reporting/affichage";
import { Definitions } from "@/features/reporting/graphique-rapport";
import { lienSur } from "@/features/reporting/liens";
import type { Indicateur, Montant } from "@/features/reporting/types";
import { formatMontant, formatPercent } from "@/lib/format";
import { cn } from "@/lib/utils";

const SUJETS: Record<string, Aplat> = {
  students: "ciel",
  attendance: "menthe",
  absences: "rose",
  late: "beurre",
  // À côté de la moyenne, déjà lilas.
  marks_entered: "peche",
  results: "lilas",
  outstanding: "beurre",
  collected_today: "menthe",
  collected_month: "ciel",
  expenses_month: "peche",
};

/** Un montant de plusieurs millions tient aussi dans sa tuile. */
function tailleMontant(entier: string): string | undefined {
  if (entier.length <= 6) return undefined;
  return entier.length <= 9 ? "text-heading" : "text-title";
}

/** « 33 815 » en grand, « ,43 USD » en petit : le texte reste entier. */
export function GrandMontant({ amount_minor, currency }: Montant) {
  const [nombre, unite] = decouperChiffre(formatMontant(amount_minor, currency));
  const [entier = "", centimes] = nombre.split(",");
  return (
    <span className={cn("whitespace-nowrap", tailleMontant(entier))}>
      {entier}
      <span className="text-[0.5em] font-medium tracking-normal">
        {centimes ? `,${centimes}` : ""}
        {"\u00a0"}
        {unite}
      </span>
    </span>
  );
}

function valeurDe(indicateur: Indicateur): React.ReactNode {
  switch (indicateur.type) {
    case "integer":
      return indicateur.value === null ? "—" : formatEntier(indicateur.value);
    case "percent":
      return indicateur.value === null
        ? "—"
        : formatPercent(Number(indicateur.value));
    case "money":
      // Une ligne par devise : elles ne s'additionnent pas.
      return (
        <span className="flex flex-col">
          {indicateur.amounts.map(({ currency, amount_minor }, rang) =>
            rang === 0 ? (
              <GrandMontant
                key={currency}
                currency={currency}
                amount_minor={amount_minor}
              />
            ) : (
              <span key={currency} className="text-headline tracking-normal">
                {formatMontant(amount_minor, currency)}
              </span>
            ),
          )}
        </span>
      );
  }
}

function contexteDe(indicateur: Indicateur): string[] {
  const elements: (string | null)[] = [
    indicateur.period,
    ...indicateur.details,
  ];
  if (indicateur.type === "money") {
    const regles = indicateur.amounts.filter(
      ({ rate }) => rate !== null && rate !== undefined,
    );
    elements.push(
      ...regles.map(({ rate, currency }) => {
        const part = `${formatPercent(Number(rate))} réglés`;
        return regles.length > 1 ? `${part} en ${currency}` : part;
      }),
    );
    for (const { amount_minor, currency } of indicateur.equivalents ?? []) {
      // Tout est déjà dans cette devise : l'équivalent répéterait le chiffre.
      if (indicateur.amounts.some((montant) => montant.currency !== currency)) {
        elements.push(
          `soit ${formatMontant(amount_minor, currency)} au taux figé`,
        );
      }
    }
  }
  return elements.filter((element): element is string => Boolean(element));
}

/**
 * Une précision (« 67 garçons ») passe à la ligne en entier. Le point qui la
 * précède sort du cadre en début de ligne : aucun ne traîne au bord.
 */
export function Precisions({ elements }: { elements: readonly string[] }) {
  return (
    <div className="overflow-hidden">
      <p className="-ml-3 flex flex-wrap">
        {elements.map((element) => (
          <span
            key={element}
            className="relative pl-3 before:absolute before:left-1 before:content-['·']"
          >
            {element}
          </span>
        ))}
      </p>
    </div>
  );
}

/** Part à dessiner : un pourcentage, ou ce qui est déjà réglé. */
function partDe(indicateur: Indicateur): number | null {
  const part =
    indicateur.type === "percent"
      ? indicateur.value
      : indicateur.type === "money"
        ? indicateur.amounts[0]?.rate
        : null;
  return part === null || part === undefined ? null : Number(part);
}

function chiffreCle(indicateur: Indicateur): ChiffreCle {
  const part = partDe(indicateur);
  return {
    libelle: indicateur.label,
    valeur: valeurDe(indicateur),
    contexte: (
      <div className="flex flex-col gap-2.5 pt-1.5">
        {part === null ? null : (
          // Le chiffre et le texte disent déjà la même chose.
          <div aria-hidden="true">
            <Avancement fait={part} total={100} libelle="" />
          </div>
        )}
        <Precisions elements={contexteDe(indicateur)} />
      </div>
    ),
    href: lienSur(indicateur.href),
    aplat: SUJETS[indicateur.code],
  };
}

export function ChiffresAccueil({
  indicateurs,
}: {
  indicateurs: readonly Indicateur[];
}) {
  if (indicateurs.length === 0) return null;
  return (
    <section aria-label="Chiffres clés" className="flex flex-col gap-3">
      <ChiffresCles
        chiffres={indicateurs.map(chiffreCle)}
        // Les chiffres d'une rangée se lisent sur la même ligne.
        className="[&_dd:first-of-type]:mt-0"
      />
      <Definitions
        titre="Comment ces chiffres sont calculés"
        elements={indicateurs.map(({ label, definition }) => ({
          term: label,
          text: definition,
        }))}
      />
    </section>
  );
}
