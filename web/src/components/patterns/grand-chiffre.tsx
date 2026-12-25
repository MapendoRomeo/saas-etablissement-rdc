import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Sépare « 33 815,43 USD » en nombre et unité ; laisse intact tout autre texte. */
export function decouperChiffre(texte: string): [string, string] {
  const [, nombre, unite] =
    /^([−-]?[\d\s\u00a0\u202f.,]*\d)[\s\u00a0\u202f]*(.*)$/u.exec(texte) ?? [];
  return nombre === undefined ? [texte, ""] : [nombre, unite ?? ""];
}

/**
 * Le nombre d'abord, l'unité ensuite, deux fois plus petite. La taille suit la
 * largeur du bloc (`@container` autour) : un long montant ne déborde pas.
 */
export function GrandChiffre({
  children,
  className,
}: {
  /** Valeur déjà formatée, unité comprise. */
  children: ReactNode;
  className?: string;
}) {
  const [nombre, unite] =
    typeof children === "string" ? decouperChiffre(children) : [children, ""];
  return (
    <span
      className={cn(
        "text-[length:clamp(1.375rem,15cqi,var(--taille-chiffre))] leading-[1.1] font-semibold tracking-[-0.035em] whitespace-nowrap tabular",
        className,
      )}
    >
      {unite ? (
        <>
          {/* Lu d'un trait : « 318,00 USD », pas un nombre puis une unité. */}
          <span className="sr-only">{children}</span>
          <span aria-hidden="true">
            {nombre}
            <span className="text-[0.5em] font-medium tracking-normal">
              {"\u00a0"}
              {unite}
            </span>
          </span>
        </>
      ) : (
        nombre
      )}
    </span>
  );
}
