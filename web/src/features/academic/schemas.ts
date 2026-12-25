/** Briques de saisie propres à la structure pédagogique. */

import { z } from "zod";
import { parseLocalizedNumber } from "@/lib/format";

const texteDecimal = (saisie: string) =>
  saisie.replace(/\s/g, "").replace(",", ".");

/** Message d'erreur d'un décimal strictement positif, sinon `null`. */
function erreurDecimal(
  saisie: string,
  decimales: number,
  maximum: number,
  message: string,
): string | null {
  const nombre = parseLocalizedNumber(saisie);
  const precision = texteDecimal(saisie).split(".")[1]?.replace(/0+$/, "") ?? "";
  return nombre !== null &&
    nombre > 0 &&
    nombre <= maximum &&
    precision.length <= decimales
    ? null
    : message;
}

export const erreurCoefficient = (saisie: string) =>
  erreurDecimal(
    saisie,
    2,
    999,
    "Le coefficient va de 0,01 à 999, avec deux décimales au plus.",
  );

export const erreurHeures = (saisie: string) =>
  erreurDecimal(
    saisie,
    1,
    60,
    "Les heures vont de 0,1 à 60 par semaine, avec une décimale au plus.",
  );

function decimalOptionnel(erreur: (saisie: string) => string | null) {
  return z
    .string()
    .superRefine((saisie, contexte) => {
      const message = saisie.trim() === "" ? null : erreur(saisie);
      if (message) contexte.addIssue({ code: "custom", message });
    })
    .transform((saisie) => texteDecimal(saisie) || null);
}

/** Décimaux envoyés en chaîne ; vide devient `null`. */
export const coefficientOptionnel = () => decimalOptionnel(erreurCoefficient);
export const heuresOptionnelles = () => decimalOptionnel(erreurHeures);

export function codeRequis(message = "Indiquez un code.") {
  return z
    .string()
    .trim()
    .min(1, message)
    .max(20, "20 caractères au plus.")
    .regex(
      /^[\p{L}\p{N}._-]+$/u,
      "Lettres, chiffres, tiret et point seulement, sans espace.",
    )
    .transform((code) => code.toUpperCase());
}

/** Entier facultatif borné ; vide devient `null`. */
export function entierOptionnel(message: string, min: number, max: number) {
  return z
    .string()
    .refine((saisie) => {
      if (saisie.trim() === "") return true;
      const nombre = parseLocalizedNumber(saisie);
      return (
        nombre !== null &&
        Number.isInteger(nombre) &&
        nombre >= min &&
        nombre <= max
      );
    }, message)
    .transform((saisie) => parseLocalizedNumber(saisie));
}

/** Décimal de l'API → texte de champ : « 2.00 » → « 2 », « 1.50 » → « 1,5 ». */
export function enChamp(valeur: string | null | undefined): string {
  return valeur ? String(Number(valeur)).replace(".", ",") : "";
}
