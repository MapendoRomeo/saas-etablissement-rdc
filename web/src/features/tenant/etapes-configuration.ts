"use client";

/** Lecture commune de l'avancement : assistant et rappel de l'accueil. */

import { useLecture } from "@/lib/api/requetes";
import { accesAutorise, pageExiste } from "@/lib/navigation/plan";
import { usePermissions, type Session } from "@/lib/session";
import type { EtapeConfiguration, MiseEnService } from "@/features/tenant/types";

/** Avancement réel de la mise en service ; suspendu sans la permission. */
export function useMiseEnService() {
  const { peut } = usePermissions();
  return useLecture<MiseEnService>(
    peut("tenant.settings.read") ? "/school/setup" : null,
  );
}

type Libelles = {
  /** Ce que l'étape apporte, tant qu'elle n'est pas commencée. */
  but: string;
  action: string;
  unite?: readonly [string, string];
};

const LIBELLES: Record<string, Libelles> = {
  identity: {
    but: "Nom, adresse et références imprimés sur les documents.",
    action: "Renseigner l'identité",
  },
  year: {
    but: "Les dates de l'année et son découpage.",
    action: "Créer l'année",
    unite: ["année", "années"],
  },
  periods: {
    but: "Le découpage de l'année où se saisissent les notes.",
    action: "Définir les périodes",
    unite: ["période", "périodes"],
  },
  structure: {
    but: "Les cycles, les années d'études et les sections de l'école.",
    action: "Définir la structure",
    unite: ["année d'études", "années d'études"],
  },
  subjects: {
    but: "Les matières enseignées et leur coefficient.",
    action: "Ajouter les matières",
    unite: ["matière", "matières"],
  },
  classes: {
    but: "Les classes de l'année et les cours qu'elles suivent.",
    action: "Créer les classes",
    unite: ["classe", "classes"],
  },
  grading: {
    but: "Les maxima, les seuils et les appréciations.",
    action: "Régler la notation",
    unite: ["barème", "barèmes"],
  },
  staff: {
    but: "Les enseignants et les cours qu'ils donnent.",
    action: "Ajouter le personnel",
    unite: ["membre du personnel", "membres du personnel"],
  },
  students: {
    but: "Les élèves, leurs parents et leur classe.",
    action: "Inscrire les élèves",
    unite: ["élève inscrit", "élèves inscrits"],
  },
  timetable: {
    but: "Les heures de cours de chaque classe.",
    action: "Préparer l'emploi du temps",
    unite: ["emploi du temps publié", "emplois du temps publiés"],
  },
  first_period: {
    but: "Les enseignants saisissent leurs notes dès qu'elle est ouverte.",
    action: "Ouvrir la période",
    // Une période close depuis compte encore : elle n'est plus « ouverte ».
    unite: ["période commencée", "périodes commencées"],
  },
  fees: {
    but: "Le minerval et les autres frais, avec leurs échéances.",
    action: "Définir les frais",
    unite: ["frais actif", "frais actifs"],
  },
  users: {
    but: "Les comptes de la direction, du secrétariat et des enseignants.",
    action: "Inviter un utilisateur",
    unite: ["compte actif", "comptes actifs"],
  },
};

/** Étapes à terminer avant celle-ci. */
export function etapesBloquantes(
  etape: EtapeConfiguration,
  toutes: readonly EtapeConfiguration[],
): EtapeConfiguration[] {
  return toutes.filter(
    (autre) => etape.requires.includes(autre.code) && !autre.done,
  );
}

export function precisionEtape(
  etape: EtapeConfiguration,
  toutes: readonly EtapeConfiguration[],
): string {
  const libelles = LIBELLES[etape.code];
  const bloquantes = etapesBloquantes(etape, toutes);
  if (!etape.done && bloquantes.length > 0) {
    return `À faire après : ${bloquantes.map((e) => e.label).join(", ")}.`;
  }
  if (etape.detail) return etape.detail;
  if (etape.count > 0 && libelles?.unite) {
    return `${etape.count} ${libelles.unite[etape.count > 1 ? 1 : 0]}`;
  }
  return etape.done ? "Terminé" : (libelles?.but ?? "");
}

export function actionEtape(etape: EtapeConfiguration): string {
  if (etape.done) return "Voir";
  // L'année existe : il reste à l'activer.
  if (etape.code === "year" && etape.count > 0) return "Activer l'année";
  if (etape.count > 0) return "Compléter";
  return LIBELLES[etape.code]?.action ?? "Ouvrir";
}

/** L'écran de l'étape existe et ce rôle peut l'ouvrir. */
export function etapeOuvrable(
  etape: EtapeConfiguration,
  session: Session,
): boolean {
  return pageExiste(etape.href) && accesAutorise(etape.href, session);
}

/** Étapes que l'utilisateur peut traiter maintenant, dans l'ordre. */
export function etapesATraiter(
  etapes: readonly EtapeConfiguration[],
  session: Session,
): EtapeConfiguration[] {
  return etapes.filter(
    (etape) =>
      !etape.done &&
      etapesBloquantes(etape, etapes).length === 0 &&
      etapeOuvrable(etape, session),
  );
}
