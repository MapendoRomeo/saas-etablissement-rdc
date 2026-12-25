import * as React from "react";
import { APLATS, aplatDe } from "@/components/patterns/aplats";
import type { Enfant } from "@/features/famille/types";
import { cn } from "@/lib/utils";

/**
 * Sépare « Makiese Bikindu Bénédicte » en nom et prénom : à la maison on dit
 * « Bénédicte », c'est donc lui qui s'écrit en grand. Le nom reste entier.
 */
export function couperNom({
  display_name: complet,
  first_name: prenom,
}: Pick<Enfant["student"], "display_name" | "first_name">): [string, string] {
  return prenom && complet !== prenom && complet.endsWith(prenom)
    ? [complet.slice(0, -prenom.length).trim(), prenom]
    : ["", complet];
}

/**
 * Le cahier d'un enfant : un protège-cahier à sa couleur, la même que ses
 * initiales, et l'étiquette blanche qui porte son nom. Le même objet se voit
 * fermé sur l'accueil et ouvert en tête du dossier.
 */
export function Cahier({
  nom,
  etiquette,
  children,
  className,
  ...props
}: Omit<React.ComponentProps<"section">, "title"> & {
  /** Nom affiché complet : il donne la couleur. */
  nom: string;
  etiquette: React.ReactNode;
}) {
  return (
    <section
      className={cn(
        "flex min-w-0 flex-col rounded-xl p-1.5",
        APLATS[aplatDe(nom)],
        className,
      )}
      {...props}
    >
      <div className="group/etiquette relative rounded-lg bg-fond p-4 text-texte-1">
        {etiquette}
      </div>
      {children}
    </section>
  );
}
