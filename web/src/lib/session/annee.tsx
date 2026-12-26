"use client";

/**
 * Année scolaire de travail : dans l'URL (`?annee=`) pour pouvoir partager un
 * écran, mémorisée par établissement pour ne pas la rechoisir à chaque page.
 * Sans choix, c'est l'année en cours de l'établissement.
 */

import * as React from "react";
import { useSearchParams } from "next/navigation";
import { useLecture } from "@/lib/api/requetes";
import { remplacerParametres } from "@/lib/navigation/url";
import { usePermissions, useSession } from "@/lib/session/session";
import type { AnneeScolaire } from "@/lib/session/types";

export const PARAMETRE_ANNEE = "annee";

export type ContexteAnneeScolaire = {
  /** Année de travail ; `null` si l'établissement n'en a pas encore. */
  annee: AnneeScolaire | null;
  /** Années consultables, la plus récente d'abord. */
  annees: AnneeScolaire[];
  choisir: (id: string) => void;
  /** L'année affichée est l'année en cours. */
  estCourante: boolean;
  /** Année clôturée ou archivée : l'écran se consulte sans se modifier. */
  lectureSeule: boolean;
};

const Contexte = React.createContext<ContexteAnneeScolaire | null>(null);

/** Préfixe `saas.` : purgée avec les autres caches locaux à la bascule. */
const cleMemoire = (tenantId: string) => `saas.annee.${tenantId}`;

function lireMemoire(tenantId: string): string | null {
  try {
    return window.localStorage.getItem(cleMemoire(tenantId));
  } catch {
    return null;
  }
}

function ecrireMemoire(tenantId: string, id: string | null): void {
  try {
    if (id) window.localStorage.setItem(cleMemoire(tenantId), id);
    else window.localStorage.removeItem(cleMemoire(tenantId));
  } catch {
    // Stockage indisponible : le choix ne vaut que pour cette page.
  }
}

export type FournisseurAnneeProps = {
  children: React.ReactNode;
  /** Années imposées, sans appel réseau (tests). */
  valeur?: AnneeScolaire[];
};

export function FournisseurAnnee({ children, valeur }: FournisseurAnneeProps) {
  const session = useSession();
  const courante = session.current_year;
  const recherche = useSearchParams();
  const demandee = recherche.get(PARAMETRE_ANNEE);
  const [memorisee, setMemorisee] = React.useState(() =>
    typeof window === "undefined" ? null : lireMemoire(session.tenant.id),
  );

  // Sans droit de lire la liste, l'utilisateur garde l'année en cours.
  const { peutUn } = usePermissions();
  const lisible = peutUn(["academic.class.read", "academic.year.manage"]);
  const lecture = useLecture<{ items: AnneeScolaire[] }>(
    valeur || !lisible ? null : "/academics/years",
    { fraicheur: 5 * 60_000 },
  );
  const connues = valeur ?? lecture.data?.items;
  const annees = React.useMemo(() => {
    const liste = connues ?? [];
    return courante && !liste.some((a) => a.id === courante.id)
      ? [courante, ...liste]
      : liste;
  }, [connues, courante]);

  const annee =
    annees.find((a) => a.id === demandee) ??
    annees.find((a) => a.id === memorisee) ??
    courante ??
    null;
  const horsAnneeCourante =
    annee !== null && annee.id !== courante?.id ? annee.id : null;

  // Un lien copié doit rouvrir la même année : l'URL la porte dès qu'elle
  // n'est pas celle par défaut, y compris après une navigation interne.
  React.useEffect(() => {
    if (horsAnneeCourante && demandee !== horsAnneeCourante) {
      remplacerParametres({ [PARAMETRE_ANNEE]: horsAnneeCourante });
    }
  }, [horsAnneeCourante, demandee]);

  const choisir = React.useCallback(
    (id: string) => {
      const retenue = id === courante?.id ? null : id;
      ecrireMemoire(session.tenant.id, retenue);
      setMemorisee(retenue);
      remplacerParametres({ [PARAMETRE_ANNEE]: retenue });
    },
    [courante?.id, session.tenant.id],
  );

  const contexte = React.useMemo<ContexteAnneeScolaire>(
    () => ({
      annee,
      annees,
      choisir,
      estCourante: annee !== null && annee.id === courante?.id,
      lectureSeule:
        annee?.status === "closed" || annee?.status === "archived",
    }),
    [annee, annees, choisir, courante?.id],
  );

  return <Contexte.Provider value={contexte}>{children}</Contexte.Provider>;
}

/**
 * Année scolaire de travail.
 *
 * @example
 * const { annee } = useAnnee();
 * useLecture(annee ? "/academics/classes" : null,
 *   { parametres: { year_id: annee?.id } });
 */
export function useAnnee(): ContexteAnneeScolaire {
  const contexte = React.useContext(Contexte);
  if (!contexte) {
    throw new Error("useAnnee doit être appelé sous FournisseurAnnee.");
  }
  return contexte;
}
