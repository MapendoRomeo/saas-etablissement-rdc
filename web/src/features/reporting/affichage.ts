/** Mise en forme des valeurs de rapport et des titres de graphique. */

import {
  EXPOSANTS,
  formatDate,
  formatDecimal,
  formatMontant,
  formatNombre,
  formatPercent,
  type Currency,
} from "@/lib/format";
import type { Aplat } from "@/components/patterns/aplats";
import type {
  ColonneRapport,
  GraphiqueAccueil,
  Montant,
  NatureColonne,
  TableauDeRapport,
  ValeurRapport,
} from "@/features/reporting/types";

export const formatEntier = (nombre: number) =>
  formatNombre(nombre, { maximumFractionDigits: 0 });

export function pluriel(nombre: number, singulier: string, plusieurs: string) {
  return `${formatEntier(nombre)} ${nombre > 1 ? plusieurs : singulier}`;
}

/** « 2026-10 » → « oct. 2026 ». */
export function formatMois(mois: string): string {
  return new Intl.DateTimeFormat("fr-FR", {
    timeZone: "UTC",
    month: "short",
    year: "numeric",
  }).format(new Date(`${mois}-01T00:00:00Z`));
}

/** « 2026-12-21 » → « 21/12 ». */
export function formatJourCourt(jour: string): string {
  const [, mois, quantieme] = jour.split("-");
  return `${quantieme}/${mois}`;
}

/** Montant sans centimes, pour une échelle : « 12 500 USD ». */
export function formatMontantRond(mineur: number, devise: Currency): string {
  return `${formatEntier(mineur / 10 ** EXPOSANTS[devise])}\u00a0${devise}`;
}

const estMontant = (valeur: ValeurRapport): valeur is Montant =>
  typeof valeur === "object" && valeur !== null;

/** Texte d'une cellule ; `null` se lit « — », jamais zéro. */
export function formatValeur(
  valeur: ValeurRapport | undefined,
  nature: NatureColonne,
): string {
  if (valeur === null || valeur === undefined) return "—";
  if (estMontant(valeur)) {
    return formatMontant(valeur.amount_minor, valeur.currency);
  }
  switch (nature) {
    case "integer":
      return formatEntier(Number(valeur));
    case "percent":
      return formatPercent(Number(valeur));
    case "decimal":
      return formatDecimal(valeur, 1);
    // Sous un titre « Taux » : les francs d'un dollar.
    case "rate":
      return `${formatDecimal(valeur, 8)}\u00a0CDF`;
    case "date":
      return formatDate(String(valeur));
    case "month":
      return formatMois(String(valeur));
    default:
      return String(valeur);
  }
}

/** Texte à gauche ; nombres, montants et pourcentages à droite. */
export function estNumerique(nature: NatureColonne): boolean {
  return ["integer", "percent", "decimal", "money", "rate"].includes(nature);
}

const nombreDe = (valeur: ValeurRapport | undefined): number | null => {
  if (valeur === null || valeur === undefined) return null;
  return Number(estMontant(valeur) ? valeur.amount_minor : valeur);
};

export type DessinGraphique = {
  titre: string;
  contexte: string;
  forme: "colonnes" | "barres";
  serie: string;
  points: { libelle: string; valeurs: { valeur: number | null } }[];
  format: (valeur: number) => string;
  maximum?: number;
  /** Couleur du sujet : l'argent, la présence, les résultats. */
  aplat: Aplat;
};

/**
 * Graphique d'un tableau de rapport. Son titre est la conclusion chiffrée ;
 * sans au moins deux points à comparer, un graphique n'éclaire rien.
 */
export function dessinerTableau(
  tableau: TableauDeRapport,
): DessinGraphique | null {
  if (!tableau.chart || tableau.rows.length < 2) return null;
  const { x, y } = tableau.chart;
  const colonne = (cle: string): ColonneRapport | undefined =>
    tableau.columns.find((candidate) => candidate.key === cle);
  const [abscisse, ordonnee] = [colonne(x), colonne(y)];
  if (!abscisse || !ordonnee) return null;
  const points = tableau.rows.map((ligne) => ({
    libelle: formatValeur(ligne.values[x], abscisse.type),
    valeurs: { valeur: nombreDe(ligne.values[y]) },
  }));
  const connus = points.filter((point) => point.valeurs.valeur !== null);
  const dernier = connus.at(-1);
  if (!dernier) return null;
  const commun = { serie: ordonnee.label, points };

  if (ordonnee.type === "money") {
    const devise = tableau.rows
      .map((ligne) => ligne.values[y])
      .find((valeur) => valeur !== undefined && estMontant(valeur));
    const code = devise && estMontant(devise) ? devise.currency : "USD";
    return {
      ...commun,
      aplat: "beurre",
      forme: "colonnes",
      titre: `${formatMontant(dernier.valeurs.valeur!, code)} encaissés en ${dernier.libelle}`,
      contexte: `Équivalent ${code} figé au taux de chaque paiement, par mois`,
      format: (valeur) => formatMontantRond(valeur, code),
    };
  }
  if (ordonnee.type === "percent") {
    return {
      ...commun,
      aplat: "menthe",
      forme: "colonnes",
      titre: `${formatPercent(dernier.valeurs.valeur!)} de présence en ${dernier.libelle}`,
      contexte: "Part des élèves présents ou en retard sur les appels validés, par mois",
      format: formatPercent,
      maximum: 100,
    };
  }
  const somme = connus.reduce((total, p) => total + p.valeurs.valeur!, 0);
  const [premier] = [...connus].sort(
    (a, b) => b.valeurs.valeur! - a.valeurs.valeur!,
  );
  if (!premier || somme === 0) return null;
  return {
    ...commun,
    // Les tranches vides aux extrémités n'apprennent rien.
    points: elaguer(points),
    aplat: "lilas",
    forme: "barres",
    titre: `${pluriel(premier.valeurs.valeur!, "bulletin", "bulletins")} sur ${formatEntier(somme)} entre ${premier.libelle.replace(/ à (moins de )?/, " et ")}`,
    contexte: "Bulletins publiés par tranche de pourcentage général",
    format: formatEntier,
  };
}

function elaguer<T extends { valeurs: { valeur: number | null } }>(
  points: readonly T[],
): T[] {
  const utile = (point: T) => Boolean(point.valeurs.valeur);
  const debut = points.findIndex(utile);
  const fin = points.findLastIndex(utile);
  return points.slice(debut, fin + 1);
}

export function dessinerAccueil(
  graphique: GraphiqueAccueil,
  aujourdhui: string,
): DessinGraphique | null {
  const points = graphique.points.map((point) => ({
    libelle: formatJourCourt(point.from),
    valeurs: { valeur: point.value === null ? null : Number(point.value) },
  }));
  const dernier = graphique.points.at(-1);
  if (!dernier) return null;
  const valeur = Number(dernier.value ?? 0);
  if (graphique.type === "money") {
    const { currency } = graphique;
    const total = points.reduce((s, p) => s + (p.valeurs.valeur ?? 0), 0);
    return {
      // La semaine en cours est incomplète : la conclusion porte sur l'ensemble.
      titre: `${formatMontant(total, currency)} encaissés en ${points.length} semaines`,
      contexte: `Équivalent ${currency} figé au taux de chaque paiement, par semaine commençant le lundi indiqué`,
      aplat: "beurre",
      forme: "colonnes",
      serie: "Encaissé",
      points,
      format: (mineur) => formatMontantRond(mineur, currency),
    };
  }
  const quand =
    dernier.from === aujourdhui
      ? "aujourd'hui"
      : `le ${formatJourCourt(dernier.from)}`;
  return {
    titre: `${formatPercent(valeur)} de présence ${quand}`,
    contexte: `${points.length} derniers jours où des appels ont été validés`,
    aplat: "menthe",
    forme: "colonnes",
    serie: "Présence",
    points,
    format: formatPercent,
    maximum: 100,
  };
}
