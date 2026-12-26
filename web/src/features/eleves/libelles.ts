/** Libellés français des énumérations de l'API et formats d'affichage. */

import type {
  Classe,
  Genre,
  Relation,
  StatutEleve,
  StatutInscription,
} from "@/features/eleves/types";

export const LIBELLES_STATUT_ELEVE: Record<StatutEleve, string> = {
  active: "Actif",
  inactive: "Parti",
  archived: "Archivé",
};

export const LIBELLES_STATUT_INSCRIPTION: Record<StatutInscription, string> = {
  draft: "Préinscription",
  active: "En cours",
  transferred: "Transféré",
  withdrawn: "Retiré",
  completed: "Terminée",
  archived: "Archivée",
};

export const LIBELLES_GENRE: Record<Genre, string> = {
  F: "Féminin",
  M: "Masculin",
};

export const LIBELLES_RELATION: Record<Relation, string> = {
  mother: "Mère",
  father: "Père",
  guardian: "Tuteur légal",
  grandparent: "Grand-parent",
  sibling: "Frère ou sœur",
  uncle_aunt: "Oncle ou tante",
  other: "Autre",
};

export const enOptions = <T extends string>(libelles: Record<T, string>) =>
  Object.entries<string>(libelles).map(([valeur, libelle]) => ({
    valeur,
    libelle,
  }));

/** « +243812345678 » → « +243 812 345 678 » ; autre pays : inchangé. */
export function formatTelephone(numero: string): string {
  const rdc = /^\+243(\d{3})(\d{3})(\d{3})$/.exec(numero.replace(/\s/g, ""));
  return rdc ? ["+243", ...rdc.slice(1)].join("\u00a0") : numero;
}

export const lienTelephone = (numero: string) =>
  `tel:${numero.replace(/[^+\d]/g, "")}`;

/** Âge révolu à une date donnée, en années. */
export function age(naissance: string, reference = new Date()): number {
  const [annee, mois, jour] = naissance.split("-").map(Number) as [
    number,
    number,
    number,
  ];
  const passe =
    reference.getMonth() + 1 > mois ||
    (reference.getMonth() + 1 === mois && reference.getDate() >= jour);
  return reference.getFullYear() - annee - (passe ? 0 : 1);
}

export function pluriel(nombre: number, singulier: string, plusieurs: string) {
  return `${nombre} ${nombre > 1 ? plusieurs : singulier}`;
}

/** « 140 inscrits » : effectif des classes lues ; vide tant qu'aucune ne l'est. */
export function inscritsDans(classes: readonly Classe[]): string | undefined {
  if (classes.length === 0) return undefined;
  const nombre = classes.reduce((somme, c) => somme + c.student_count, 0);
  return `${new Intl.NumberFormat("fr-FR").format(nombre)} ${
    nombre > 1 ? "inscrits" : "inscrit"
  }`;
}
