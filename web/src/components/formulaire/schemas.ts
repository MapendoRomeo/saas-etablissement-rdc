/**
 * Briques Zod communes aux formulaires : messages en français (UX § 12.2) et
 * valeurs prêtes pour l'API (texte rogné, montant en unité mineure, vide → null).
 */

import { z } from "zod";
import {
  enUniteMineure,
  parseLocalizedNumber,
  type Currency,
} from "@/lib/format";

/** Texte obligatoire. @example nom: texteRequis("Indiquez le nom de l'élève.") */
export function texteRequis(message: string, max = 200) {
  return z
    .string()
    .trim()
    .min(1, message)
    .max(max, `${max} caractères au maximum.`);
}

/** Texte facultatif ; une saisie vide devient `null`. */
export function texteOptionnel(max = 500) {
  return z
    .string()
    .trim()
    .max(max, `${max} caractères au maximum.`)
    .transform((valeur) => (valeur === "" ? null : valeur));
}

/** Choix obligatoire dans une liste. */
export function choixRequis(message: string) {
  return z.string().min(1, message);
}

/** Choix facultatif ; aucun choix devient `null`. */
export function choixOptionnel() {
  return z.string().transform((valeur) => (valeur === "" ? null : valeur));
}

const DATE_ISO = /^\d{4}-\d{2}-\d{2}$/;

export function dateRequise(message = "Indiquez une date.") {
  return z.string().regex(DATE_ISO, message);
}

export function dateOptionnelle() {
  return z
    .string()
    .refine((v) => v === "" || DATE_ISO.test(v), "Indiquez une date valide.")
    .transform((valeur) => (valeur === "" ? null : valeur));
}

export function emailOptionnel() {
  return z
    .string()
    .trim()
    .refine(
      (v) => v === "" || z.email().safeParse(v).success,
      "Indiquez une adresse e-mail valide.",
    )
    .transform((valeur) => (valeur === "" ? null : valeur));
}

export type OptionsMontant = {
  message?: string;
  /** Accepte zéro (non par défaut). */
  zero?: boolean;
};

/**
 * Montant dans une devise connue ; la valeur validée est l'entier en unité
 * mineure attendu par l'API (`amount_minor`).
 */
export function montantRequis(
  devise: Currency,
  { message, zero = false }: OptionsMontant = {},
) {
  const defaut =
    devise === "CDF"
      ? "Indiquez un montant en francs, sans centimes."
      : "Indiquez un montant valide.";
  return z
    .string()
    .refine((saisie) => {
      const mineur = enUniteMineure(saisie, devise);
      return mineur !== null && (zero || mineur > 0);
    }, message ?? defaut)
    .transform((saisie) => enUniteMineure(saisie, devise) ?? 0);
}

/** Décimal positif (coefficient, taux, pourcentage), rendu « 1.50 ». */
export function decimalRequis(message: string, max = 1_000_000) {
  return z
    .string()
    .refine((saisie) => {
      const valeur = parseLocalizedNumber(saisie);
      return valeur !== null && valeur >= 0 && valeur <= max;
    }, message)
    .transform((saisie) => saisie.replace(/\s/g, "").replace(",", "."));
}

export function entierRequis(message: string, min = 0, max = 100_000) {
  return z
    .string()
    .refine((saisie) => {
      const valeur = parseLocalizedNumber(saisie);
      return (
        valeur !== null &&
        Number.isInteger(valeur) &&
        valeur >= min &&
        valeur <= max
      );
    }, message)
    .transform((saisie) => parseLocalizedNumber(saisie) ?? 0);
}

/** Note sur `max`, facultative : « 14,5 » → « 14.5 », vide → `null`. */
export function noteOptionnelle(max = 20) {
  return z
    .string()
    .refine((saisie) => {
      if (saisie.trim() === "") return true;
      const note = parseLocalizedNumber(saisie);
      return note !== null && note >= 0 && note <= max;
    }, `La note doit être comprise entre 0 et ${max}.`)
    .transform((saisie) => {
      const texte = saisie.replace(/\s/g, "").replace(",", ".");
      return texte === "" ? null : texte;
    });
}
