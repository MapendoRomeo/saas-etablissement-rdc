/** Schémas de saisie des élèves et des tuteurs, champs nommés comme l'API. */

import { z } from "zod";
import {
  choixOptionnel,
  choixRequis,
  dateRequise,
  emailOptionnel,
  texteOptionnel,
  texteRequis,
} from "@/components/formulaire";
import { aujourdhui } from "@/lib/format";
import type { Eleve, Tuteur } from "@/features/eleves/types";

/** L'API vérifie et normalise le numéro ; ici, on écarte les fautes visibles. */
export function telephoneOptionnel() {
  return z
    .string()
    .trim()
    .refine(
      (v) => v === "" || /^[+\d][\d\s().\/-]{7,23}$/.test(v),
      "Indiquez un numéro valide, par exemple 0812 345 678.",
    )
    .transform((valeur) => (valeur === "" ? null : valeur));
}

const champsEleve = {
  last_name: texteRequis("Indiquez le nom de l'élève.", 100),
  middle_name: texteOptionnel(100),
  first_name: texteRequis("Indiquez le prénom de l'élève.", 100),
  gender: choixRequis("Indiquez le sexe de l'élève."),
  birth_date: dateRequise("Indiquez la date de naissance.").refine(
    (date) => date < aujourdhui(),
    "La date de naissance doit être passée.",
  ),
  birth_place: texteOptionnel(120),
  nationality: texteOptionnel(80),
  address: texteOptionnel(300),
  phone: telephoneOptionnel(),
  email: emailOptionnel(),
  permit_number: texteOptionnel(40),
  category_id: choixOptionnel(),
  notes: texteOptionnel(2000),
};

const identiteTuteur = {
  last_name: z.string().trim().max(100, "100 caractères au maximum."),
  middle_name: texteOptionnel(100),
  first_name: z.string().trim().max(100, "100 caractères au maximum."),
  phone: telephoneOptionnel(),
  email: emailOptionnel(),
  occupation: texteOptionnel(120),
};

/** Tuteur à rattacher : fiche existante (`guardian_id`) ou nouvelle fiche. */
export const schemaLien = z
  .object({
    guardian_id: z.string(),
    relationship_type: choixRequis("Indiquez le lien avec l'élève."),
    ...identiteTuteur,
    is_primary: z.boolean(),
    is_legal: z.boolean(),
  })
  .superRefine((tuteur, contexte) => {
    if (tuteur.guardian_id) return;
    for (const [champ, message] of [
      ["last_name", "Indiquez le nom du tuteur."],
      ["first_name", "Indiquez le prénom du tuteur."],
    ] as const) {
      if (!tuteur[champ]) {
        contexte.addIssue({ code: "custom", path: [champ], message });
      }
    }
    if (tuteur.is_primary && !tuteur.phone && !tuteur.email) {
      contexte.addIssue({
        code: "custom",
        path: ["phone"],
        message:
          "Indiquez un téléphone ou une adresse e-mail pour joindre le tuteur principal.",
      });
    }
  });

export type SaisieLien = z.input<typeof schemaLien>;

export const LIEN_VIDE: SaisieLien = {
  guardian_id: "",
  relationship_type: "",
  last_name: "",
  middle_name: "",
  first_name: "",
  phone: "",
  email: "",
  occupation: "",
  is_primary: false,
  is_legal: false,
};

/** Une fiche existante n'envoie que son identifiant et le lien. */
export function lienPourApi(lien: z.output<typeof schemaLien>) {
  const { guardian_id, relationship_type, is_primary, is_legal, ...identite } =
    lien;
  const commun = { relationship_type, is_primary, is_legal };
  return guardian_id ? { guardian_id, ...commun } : { ...identite, ...commun };
}

export const schemaNouvelEleve = z.object({
  ...champsEleve,
  matricule: texteOptionnel(40),
  guardians: z.array(schemaLien).min(1, "Ajoutez au moins un tuteur."),
  class_id: choixOptionnel(),
  enrollment_date: dateRequise("Indiquez la date d'inscription.").refine(
    (date) => date <= aujourdhui(),
    "La date ne peut pas être dans le futur.",
  ),
  /** Dossier incomplet ; sans classe choisie, la case ne se montre pas. */
  draft: z.boolean(),
});

export const ELEVE_VIDE = {
  last_name: "",
  middle_name: "",
  first_name: "",
  gender: "",
  birth_date: "",
  birth_place: "",
  nationality: "",
  address: "",
  phone: "",
  email: "",
  permit_number: "",
  category_id: "",
  notes: "",
};

export const schemaModificationEleve = z.object({
  ...champsEleve,
  matricule: texteRequis("Le matricule est obligatoire.", 40),
  admission_date: dateRequise("Indiquez la date d'admission."),
});

export function valeursEleve(
  eleve: Eleve,
): z.input<typeof schemaModificationEleve> {
  return {
    last_name: eleve.last_name,
    middle_name: eleve.middle_name ?? "",
    first_name: eleve.first_name,
    gender: eleve.gender ?? "",
    birth_date: eleve.birth_date ?? "",
    birth_place: eleve.birth_place ?? "",
    nationality: eleve.nationality ?? "",
    address: eleve.address ?? "",
    phone: eleve.phone ?? "",
    email: eleve.email ?? "",
    permit_number: eleve.permit_number ?? "",
    category_id: eleve.category?.id ?? "",
    notes: eleve.notes ?? "",
    matricule: eleve.matricule,
    admission_date: eleve.admission_date,
  };
}

/** Coordonnées d'un tuteur, communes à tous ses enfants. */
export const schemaTuteur = z.object({
  last_name: texteRequis("Indiquez le nom du tuteur.", 100),
  middle_name: texteOptionnel(100),
  first_name: texteRequis("Indiquez le prénom du tuteur.", 100),
  gender: choixOptionnel(),
  phone: telephoneOptionnel(),
  email: emailOptionnel(),
  address: texteOptionnel(300),
  occupation: texteOptionnel(120),
});

export function valeursTuteur(tuteur: Tuteur): z.input<typeof schemaTuteur> {
  return {
    last_name: tuteur.person.last_name,
    middle_name: tuteur.person.middle_name ?? "",
    first_name: tuteur.person.first_name,
    gender: tuteur.gender ?? "",
    phone: tuteur.phone ?? "",
    email: tuteur.email ?? "",
    address: tuteur.address ?? "",
    occupation: tuteur.occupation ?? "",
  };
}
