/**
 * Ticket de sélection d'établissement conservé en `sessionStorage`
 * (US-02-04, UX-AUTH-02).
 *
 * Il est court (5 minutes côté API, expiration contrôlée aussi côté client),
 * limité à l'onglet courant, ne contient jamais de jeton de session et est
 * échangé une seule fois contre une session scopée via le BFF. En cas
 * d'expiration ou de contenu invalide, il est ignoré et effacé.
 */

import type { AppartenanceActive } from "@/lib/api/auth";

/** Clé de stockage locale ; le préfixe `saas.` la fait purger à la bascule. */
export const CLE_SELECTION = "saas.selection";

export type SelectionEnAttente = {
  selection_ticket: string;
  /** Échéance en millisecondes depuis l'époque Unix. */
  expire_le: number;
  user_id: string;
  email: string;
  memberships: AppartenanceActive[];
};

export type DonneesSelection = {
  selection_ticket: string;
  selection_expires_in: number;
  user_id: string;
  email: string;
  memberships: AppartenanceActive[];
};

function stockageSession(): Storage | null {
  try {
    if (typeof window === "undefined") return null;
    return window.sessionStorage;
  } catch {
    return null;
  }
}

function estAppartenance(valeur: unknown): valeur is AppartenanceActive {
  if (typeof valeur !== "object" || valeur === null) return false;
  const appartenance = valeur as Record<string, unknown>;
  return (
    typeof appartenance.membership_id === "string" &&
    typeof appartenance.tenant_id === "string" &&
    typeof appartenance.tenant_name === "string"
  );
}

function estSelectionValide(valeur: unknown): valeur is SelectionEnAttente {
  if (typeof valeur !== "object" || valeur === null) return false;
  const selection = valeur as Record<string, unknown>;
  return (
    typeof selection.selection_ticket === "string" &&
    selection.selection_ticket.trim() !== "" &&
    typeof selection.expire_le === "number" &&
    Number.isFinite(selection.expire_le) &&
    typeof selection.user_id === "string" &&
    typeof selection.email === "string" &&
    Array.isArray(selection.memberships) &&
    selection.memberships.every(estAppartenance)
  );
}

export function enregistrerSelection(donnees: DonneesSelection): void {
  const stockage = stockageSession();
  if (!stockage) return;
  const valeur: SelectionEnAttente = {
    selection_ticket: donnees.selection_ticket,
    expire_le: Date.now() + donnees.selection_expires_in * 1000,
    user_id: donnees.user_id,
    email: donnees.email,
    memberships: donnees.memberships.map((appartenance) => ({
      membership_id: appartenance.membership_id,
      tenant_id: appartenance.tenant_id,
      tenant_name: appartenance.tenant_name,
      roles: appartenance.roles,
      is_owner: appartenance.is_owner,
      last_opened_at: appartenance.last_opened_at,
    })),
  };
  try {
    stockage.setItem(CLE_SELECTION, JSON.stringify(valeur));
  } catch {
    // Stockage indisponible (navigation privée, quota) : l'écran retombera
    // sur la vérification de session.
  }
}

export function effacerSelection(): void {
  try {
    stockageSession()?.removeItem(CLE_SELECTION);
  } catch {
    // Ignoré : rien à effacer si le stockage est inaccessible.
  }
}

export function lireSelection(): SelectionEnAttente | null {
  const stockage = stockageSession();
  if (!stockage) return null;
  let brut: string | null;
  try {
    brut = stockage.getItem(CLE_SELECTION);
  } catch {
    return null;
  }
  if (!brut) return null;
  let analyse: unknown;
  try {
    analyse = JSON.parse(brut);
  } catch {
    effacerSelection();
    return null;
  }
  if (!estSelectionValide(analyse)) {
    effacerSelection();
    return null;
  }
  if (analyse.expire_le <= Date.now()) {
    effacerSelection();
    return null;
  }
  return analyse;
}
