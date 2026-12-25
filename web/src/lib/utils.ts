import { clsx, type ClassValue } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

/**
 * tailwind-merge doit connaître les tailles de texte du design system
 * (`text-caption`, `text-small`, `text-body`…) pour ne pas les confondre avec
 * les couleurs (`text-texte-2`) : sans cette déclaration, `text-small` est
 * supprimé dès qu'une couleur de texte le suit.
 */
const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      text: [
        "etiquette",
        "micro",
        "caption",
        "small",
        "body",
        "body-lg",
        "headline",
        "title",
        "heading",
        "display",
        "mono",
        "chiffre",
        "solde",
        "encaisse",
        "taux",
        "filigrane",
        "unite",
        "unite-ligne",
        "unite-saisie",
      ],
    },
  },
});

/** Fusionne des classes conditionnelles en respectant les tokens du design system. */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
