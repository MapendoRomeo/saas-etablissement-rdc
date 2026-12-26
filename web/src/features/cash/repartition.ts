/**
 * Aperçu immédiat d'un encaissement : conversion, proposition d'affectation et
 * crédit. Mêmes règles que l'API (`module-cash/src/repartition.rs`), en entiers
 * exacts. L'API recalcule tout et refuse un aperçu qui ne correspond plus.
 */

import { EXPOSANTS, type Currency } from "@/lib/format";
import type { TauxApplique } from "@/features/cash/types";

type TauxConversion = Pick<
  TauxApplique,
  "from_currency" | "to_currency" | "rate"
>;

const DEUX = BigInt(2);
const DIX = BigInt(10);

/** « 2847.55 » → 284755 / 100. */
function enFraction(decimal: string): [bigint, bigint] {
  const [entier = "0", decimales = ""] = decimal.split(".");
  return [BigInt(entier + decimales), DIX ** BigInt(decimales.length)];
}

function diviser(numerateur: bigint, denominateur: bigint): number {
  return Number((DEUX * numerateur + denominateur) / (DEUX * denominateur));
}

/** Convertit vers l'autre devise du taux, arrondi une fois au plus proche. */
export function convertir(
  mineur: number,
  de: Currency,
  taux: TauxConversion,
): number {
  const [numerateur, denominateur] = enFraction(taux.rate);
  const direct = de === taux.from_currency;
  const vers = direct ? taux.to_currency : taux.from_currency;
  const echelle = DIX ** BigInt(EXPOSANTS[vers]);
  const unite = DIX ** BigInt(EXPOSANTS[de]);
  const montant = BigInt(mineur) * echelle;
  return direct
    ? diviser(montant * numerateur, denominateur * unite)
    : diviser(montant * denominateur, numerateur * unite);
}

export type PartDemandee = {
  facture: string;
  devise: Currency;
  /** Dans la devise de la facture. */
  montant: number;
};

export type Repartition = {
  /** Excédent, dans la devise du paiement. */
  credit: number;
  /** Équivalent du paiement dans la devise de référence, si elle diffère. */
  equivalent: number | null;
  /** Part de chaque facture, dans la devise du paiement. */
  parts: ReadonlyMap<string, number>;
};

export type RefusRepartition =
  | { motif: "taux" }
  | { motif: "depassement"; disponible: number; devise: Currency }
  | { motif: "part"; facture: string };

export type EntreeRepartition = {
  montant: number;
  devise: Currency;
  reference: Currency;
  taux: TauxConversion | null;
  parts: readonly PartDemandee[];
};

const somme = (parts: readonly PartDemandee[]) =>
  parts.reduce((total, part) => total + part.montant, 0);

function partCumulee(total: number, cumul: number, sur: number): number {
  return sur === 0 ? 0 : diviser(BigInt(total) * BigInt(cumul), BigInt(sur));
}

export function repartir({
  montant,
  devise,
  reference,
  taux,
  parts,
}: EntreeRepartition):
  | { ok: true; repartition: Repartition }
  | { ok: false; refus: RefusRepartition } {
  const directes = parts.filter((part) => part.devise === devise);
  const converties = parts.filter((part) => part.devise !== devise);
  if (!taux && (converties.length > 0 || devise !== reference)) {
    return { ok: false, refus: { motif: "taux" } };
  }
  const direct = somme(directes);
  if (direct > montant) {
    return {
      ok: false,
      refus: { motif: "depassement", disponible: montant, devise },
    };
  }
  let consomme = 0;
  const converti = somme(converties);
  const autre = converties[0]?.devise;
  if (taux && autre) {
    const reste = montant - direct;
    const equivalent = convertir(reste, devise, taux);
    if (converti > equivalent) {
      return {
        ok: false,
        refus: { motif: "depassement", disponible: equivalent, devise: autre },
      };
    }
    consomme =
      converti === equivalent
        ? reste
        : Math.min(reste, convertir(converti, autre, taux));
  }

  const details = new Map<string, number>();
  let cumul = 0;
  for (const part of parts) {
    let paye = part.montant;
    if (part.devise !== devise) {
      const avant = partCumulee(consomme, cumul, converti);
      cumul += part.montant;
      paye = partCumulee(consomme, cumul, converti) - avant;
    }
    if (paye <= 0) {
      return { ok: false, refus: { motif: "part", facture: part.facture } };
    }
    details.set(part.facture, paye);
  }
  return {
    ok: true,
    repartition: {
      credit: montant - direct - consomme,
      equivalent:
        taux && devise !== reference ? convertir(montant, devise, taux) : null,
      parts: details,
    },
  };
}

export type FactureAPayer = {
  id: string;
  currency: Currency;
  balance_minor: number;
};

/**
 * Affecte le montant dans l'ordre reçu (échéance la plus ancienne d'abord), sans
 * dépasser ni un solde ni le paiement. Les factures à convertir sont ignorées
 * sans taux en vigueur.
 */
export function proposerAffectations(
  factures: readonly FactureAPayer[],
  montant: number,
  devise: Currency,
  taux: TauxConversion | null,
): Map<string, number> {
  const parts: PartDemandee[] = [];
  let directes = 0;
  let converties = 0;
  let autre: Currency | null = null;
  for (const facture of factures) {
    let disponible: number;
    if (facture.currency === devise) {
      const consomme =
        autre && taux ? convertir(converties, autre, taux) : 0;
      disponible = montant - directes - consomme;
    } else {
      if (!taux) continue;
      autre = facture.currency;
      disponible = convertir(montant - directes, devise, taux) - converties;
    }
    const part = Math.min(facture.balance_minor, disponible);
    if (part <= 0) continue;
    if (facture.currency === devise) directes += part;
    else converties += part;
    parts.push({ facture: facture.id, devise: facture.currency, montant: part });
  }
  // L'arrondi d'un mélange de devises peut dépasser d'une unité : la dernière
  // part convertie s'ajuste sur le calcul exact.
  for (;;) {
    const essai = repartir({ montant, devise, reference: devise, taux, parts });
    if (essai.ok || parts.length === 0) break;
    const { refus } = essai;
    const index =
      refus.motif === "part"
        ? parts.findIndex((part) => part.facture === refus.facture)
        : refus.motif === "depassement"
          ? parts.findLastIndex((part) => part.devise === refus.devise)
          : parts.length - 1;
    const part = parts[index]!;
    const exces =
      refus.motif === "depassement"
        ? somme(parts.filter((p) => p.devise === refus.devise)) -
          refus.disponible
        : part.montant;
    if (exces >= part.montant) parts.splice(index, 1);
    else parts[index] = { ...part, montant: part.montant - exces };
  }
  return new Map(parts.map((part) => [part.facture, part.montant]));
}

/**
 * Plus petit montant dans `devise` qui solde toutes les factures ; `null` si une
 * conversion est nécessaire sans taux.
 */
export function montantPourSolder(
  factures: readonly FactureAPayer[],
  devise: Currency,
  taux: TauxConversion | null,
): number | null {
  const direct = factures
    .filter((facture) => facture.currency === devise)
    .reduce((total, facture) => total + facture.balance_minor, 0);
  const autres = factures.filter((facture) => facture.currency !== devise);
  if (autres.length === 0) return direct;
  if (!taux) return null;
  const autre = autres[0]!.currency;
  const du = autres.reduce((total, facture) => total + facture.balance_minor, 0);
  let converti = convertir(du, autre, taux);
  while (convertir(converti, devise, taux) < du) converti += 1;
  return direct + converti;
}
