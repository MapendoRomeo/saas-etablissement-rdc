/**
 * Montants en grand. Une devise garde sa couleur sur tous les écrans d'argent :
 * au guichet, passer du dollar au franc change l'aplat sous les yeux du caissier.
 */

import type { ReactNode } from "react";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { formatMontant, type Currency } from "@/lib/format";
import { cn } from "@/lib/utils";

const APLAT_DEVISE: Record<Currency, Aplat> = { USD: "menthe", CDF: "ciel" };

export const aplatDevise = (devise: Currency) => APLATS[APLAT_DEVISE[devise]];

/** L'encre seule, pour une barre posée sur la feuille. */
export const ENCRE_DEVISE: Record<Currency, string> = {
  USD: "text-encre-menthe",
  CDF: "text-encre-ciel",
};

/** « en dollars », « en francs ». */
export const NOM_DEVISE: Record<Currency, string> = {
  USD: "dollars",
  CDF: "francs",
};

/** Le chiffre de l'écran : aussi grand que son aplat le permet, sans déborder. */
export function MontantGeant({
  mineur,
  devise,
  taille = 4.5,
  className,
}: {
  mineur: number;
  devise: Currency;
  /** Taille la plus haute, en rem ; 4,5 pour le chiffre principal. */
  taille?: number;
  className?: string;
}) {
  const texte = formatMontant(mineur, devise);
  return (
    <span className={cn("@container block w-full min-w-0", className)}>
      <span
        className="block leading-none whitespace-nowrap"
        style={{
          fontSize: `clamp(1.5rem, ${Math.round(212 / texte.length)}cqi, ${taille}rem)`,
        }}
      >
        <GrandChiffre className="text-[length:inherit] leading-none tracking-tighter">
          {texte}
        </GrandChiffre>
      </span>
    </span>
  );
}

/** Précision en capsule, au bas d'un aplat ; un lien quand elle mène plus loin. */
export const CAPSULE =
  "inline-flex min-h-9 items-center gap-1.5 rounded-full bg-fond px-3.5 text-small font-semibold text-texte-1 tabular transition-transform duration-150 ease-out pointer-coarse:min-h-11";

/** Trait de coupe d'un coupon : pointillé et deux encoches de la couleur du fond. */
export function Decoupe() {
  return (
    <span aria-hidden="true" className="relative -mx-6 block md:-mx-8">
      <span className="absolute top-1/2 left-0 size-6 -translate-x-1/2 -translate-y-1/2 rounded-full bg-fond" />
      <span className="absolute top-1/2 right-0 size-6 translate-x-1/2 -translate-y-1/2 rounded-full bg-fond" />
      <span className="mx-6 block border-t-2 border-dashed border-current opacity-30" />
    </span>
  );
}

/** Coupon : ce qui a été payé au-dessus de la découpe, ce qui en reste dessous. */
export function Coupon({
  devise,
  annule = false,
  haut,
  bas,
  className,
}: {
  devise: Currency;
  /** Un paiement annulé ne compte plus : il perd la couleur de sa devise. */
  annule?: boolean;
  haut: ReactNode;
  bas: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex min-w-0 flex-col gap-6 overflow-hidden rounded-xl p-6 md:p-8",
        annule ? APLATS.brume : aplatDevise(devise),
        className,
      )}
    >
      {haut}
      <Decoupe />
      {bas}
    </div>
  );
}
