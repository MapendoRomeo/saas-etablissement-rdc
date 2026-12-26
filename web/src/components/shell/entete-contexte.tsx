"use client";

/**
 * Lien entre l'en-tête d'une page et la barre d'outils : la page y déclare son
 * titre et son parent ; la barre rappelle le titre quand il sort de l'écran.
 */

import * as React from "react";

export type LienParent = { libelle: string; href: string };

export type EnteteCourant = {
  titre: string;
  parent: LienParent | null;
  /** Le titre de la page est visible à l'écran. */
  titreVisible: boolean;
};

type Contexte = {
  entete: EnteteCourant | null;
  definir: (entete: EnteteCourant | null) => void;
};

const ContexteEntete = React.createContext<Contexte | null>(null);

export function FournisseurEntete({ children }: { children: React.ReactNode }) {
  const [entete, definir] = React.useState<EnteteCourant | null>(null);
  const valeur = React.useMemo(() => ({ entete, definir }), [entete]);
  return (
    <ContexteEntete.Provider value={valeur}>{children}</ContexteEntete.Provider>
  );
}

export function useEnteteCourant(): EnteteCourant | null {
  return React.useContext(ContexteEntete)?.entete ?? null;
}

/** Sans coque (test, page isolée), la déclaration est sans effet. */
export function useDefinirEntete(): Contexte["definir"] | undefined {
  return React.useContext(ContexteEntete)?.definir;
}
