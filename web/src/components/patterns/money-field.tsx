import * as React from "react";
import { Input } from "@/components/ui/input";
import { formatAmount, type Currency } from "@/lib/format";
import { cn } from "@/lib/utils";

export type MoneyFieldProps = Omit<
  React.ComponentProps<"input">,
  "type" | "inputMode"
> & {
  /** Devise du montant saisi — toujours affichée accolée au champ (UX-05). */
  currency: Currency;
  /**
   * Équivalent à afficher lorsque la devise diffère de la devise de référence.
   * Calculé côté serveur (aucune arithmétique monétaire côté client) et
   * toujours présenté avec la mention « Équivalent ».
   */
  equivalent?: { amount: string; currency: Currency };
};

/**
 * Saisie de montant (guide frontend § B.4, UX § 10.6) : clavier numérique,
 * séparateur décimal local accepté (`,` et `.`), devise explicite accolée et
 * aperçu facultatif de l'équivalent.
 */
export function MoneyField({
  currency,
  equivalent,
  className,
  id,
  "aria-describedby": description,
  ...props
}: MoneyFieldProps) {
  const idDevise = React.useId();
  return (
    <div className="flex flex-col gap-1">
      <div className="relative">
        <Input
          id={id}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          // Le franc congolais n'a pas de centimes.
          placeholder={currency === "CDF" ? "0" : "0,00"}
          className={cn("pr-14 text-right tabular", className)}
          aria-describedby={[idDevise, description].filter(Boolean).join(" ")}
          {...props}
        />
        <span
          id={idDevise}
          className="pointer-events-none absolute inset-y-0 right-3.5 flex items-center text-small font-medium text-texte-2"
        >
          {currency}
        </span>
      </div>
      {equivalent ? (
        <p className="text-caption text-texte-2">
          Équivalent : {formatAmount(equivalent.amount, equivalent.currency)}
        </p>
      ) : null}
    </div>
  );
}
