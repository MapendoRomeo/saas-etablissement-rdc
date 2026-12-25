/**
 * Repère d'une matière : son abrégé sur la couleur de son cahier, la même à
 * l'emploi du temps, aux notes et au bulletin. Le nom est toujours écrit à côté.
 */

import {
  APLATS,
  aplatMatiere,
  type Aplat,
} from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";

const PETITS_MOTS = /^(de|du|des|la|le|les|et|en|à|au|aux|l|d)$/i;

/** « Mathématiques » → « Ma », « Éducation physique » → « Ép ». */
export function abregeMatiere(nom: string): string {
  const mots = nom
    .split(/[\s'’-]+/)
    .filter((mot) => mot !== "" && !PETITS_MOTS.test(mot));
  const [premier = nom, second] = mots;
  return second
    ? `${premier[0]!.toUpperCase()}${second[0]!.toLowerCase()}`
    : premier.slice(0, 2);
}

/** L'encre d'une matière, seule : une barre, un trait sur la feuille. */
const ENCRES: Record<Aplat, string> = {
  menthe: "text-encre-menthe",
  ciel: "text-encre-ciel",
  lilas: "text-encre-lilas",
  rose: "text-encre-rose",
  beurre: "text-encre-beurre",
  peche: "text-encre-peche",
  sauge: "text-encre-sauge",
  brume: "text-encre-brume",
};

export const encreMatiere = (nom: string) => ENCRES[aplatMatiere(nom)];

const TAILLES = {
  sm: "size-7 rounded-sm text-micro",
  md: "size-9 rounded-md text-small",
  lg: "size-16 rounded-lg text-title",
} as const;

export function PastilleMatiere({
  nom,
  taille = "md",
  className,
}: {
  nom: string;
  taille?: keyof typeof TAILLES;
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex shrink-0 items-center justify-center font-semibold select-none",
        TAILLES[taille],
        APLATS[aplatMatiere(nom)],
        className,
      )}
    >
      {abregeMatiere(nom)}
    </span>
  );
}
