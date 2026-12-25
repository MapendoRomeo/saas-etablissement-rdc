"use client";

import {
  useEcriture,
  useLecture,
  type OptionsLecture,
} from "@/lib/api/requetes";
import type { NotificationRecue } from "./types";

/** Le compteur est relu toutes les deux minutes, onglet visible seulement. */
const INTERVALLE_COMPTEUR_MS = 120_000;

export function useCompteurNonLues() {
  return useLecture<{ unread: number }>("/notifications/count", {
    fraicheur: 60_000,
    intervalle: INTERVALLE_COMPTEUR_MS,
  });
}

export type PageNotifications = {
  items: NotificationRecue[];
  page: number;
  page_size: number;
  total: number;
  unread: number;
};

export function useNotifications(options: OptionsLecture) {
  return useLecture<PageNotifications>("/notifications", options);
}

export function useMarquerLue() {
  return useEcriture<string, NotificationRecue>({
    chemin: (id) => `/notifications/${id}/read`,
    corps: () => undefined,
    invalide: ["/notifications"],
  });
}

export function useToutMarquerLu() {
  return useEcriture<void, { updated: number; unread: number }>({
    chemin: "/notifications/read-all",
    corps: () => undefined,
    invalide: ["/notifications"],
  });
}

/**
 * Chemin interne d'une notification, ou `null`. L'API ne renvoie que des
 * chemins de l'application ; on ne suit rien d'autre.
 */
export function lienInterne(lien: string | null): string | null {
  return lien && /^\/(?![/\\])/.test(lien) ? lien : null;
}
