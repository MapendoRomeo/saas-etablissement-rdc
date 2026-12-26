/**
 * En tête d'un rapport, deux à quatre totaux de son premier tableau : la réponse
 * avant le détail. Un total par devise ne se résume pas en un chiffre : on
 * laisse alors le tableau parler.
 */

import type { Aplat } from "@/components/patterns/aplats";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import {
  estNumerique,
  formatValeur,
} from "@/features/reporting/affichage";
import type { Rapport } from "@/features/reporting/types";

const APLATS_CHIFFRES: readonly Aplat[] = ["ciel", "beurre", "menthe", "lilas"];

export function ChiffresRapport({ rapport }: { rapport: Rapport }) {
  const tableau = rapport.tables.find(({ totals }) => totals.length === 1);
  const total = tableau?.totals[0];
  // Un graphique dit déjà la conclusion.
  if (!tableau || !total || rapport.tables.some(({ chart }) => chart)) {
    return null;
  }
  const chiffres = tableau.columns
    .filter(({ key, type }) => estNumerique(type) && Boolean(total.values[key]))
    .slice(0, APLATS_CHIFFRES.length);
  if (chiffres.length < 2) return null;
  return (
    <section aria-label="Totaux du rapport">
      <ChiffresCles
        chiffres={chiffres.map(({ key, label, type }, rang) => ({
          libelle: label,
          valeur: formatValeur(total.values[key], type),
          contexte: `Année ${rapport.year.name}`,
          aplat: APLATS_CHIFFRES[rang],
        }))}
      />
    </section>
  );
}
