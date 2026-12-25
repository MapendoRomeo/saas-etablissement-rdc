"use client";

/**
 * Lectures et écritures de l'API dans les composants (TanStack Query).
 *
 * La clé de cache est dérivée du chemin et des paramètres : un écran n'a pas de
 * clé à inventer, et une écriture invalide par préfixe de chemin. Le cache est
 * vidé au changement d'établissement (rechargement complet de la page).
 */

import * as React from "react";
import {
  QueryClient,
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from "@tanstack/react-query";
import { toast } from "sonner";
import {
  appelApi,
  nouvelIdentifiant,
  type EchecApi,
  type MethodeApi,
  type OptionsAppel,
  type ParametresApi,
} from "@/lib/api/client";

/** Échec d'API levé dans TanStack Query ; mêmes champs que `EchecApi`. */
export class ErreurApi extends Error {
  readonly statut: number;
  readonly code: string;
  readonly details: string[];
  readonly requestId?: string;
  readonly data?: unknown;

  constructor(echec: Omit<EchecApi, "ok">) {
    super(echec.message);
    this.name = "ErreurApi";
    this.statut = echec.statut;
    this.code = echec.code;
    this.details = echec.details;
    this.requestId = echec.requestId;
    this.data = echec.data;
  }
}

/** Enveloppe des listes paginées de l'API. */
export type PageApi<T> = {
  items: T[];
  page: number;
  page_size: number;
  total: number;
};

const RACINE = "api";

function normaliser(chemin: string): string {
  return `/${chemin.replace(/^\/+/, "")}`;
}

/** Clé de cache d'une lecture. */
export function cleLecture(chemin: string, parametres?: ParametresApi) {
  return parametres
    ? ([RACINE, normaliser(chemin), parametres] as const)
    : ([RACINE, normaliser(chemin)] as const);
}

export function creerClientRequetes(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        gcTime: 5 * 60_000,
        refetchOnWindowFocus: false,
        // Une erreur métier ne change pas en réessayant ; une coupure, si.
        retry: (essais, erreur) =>
          essais < 2 &&
          erreur instanceof ErreurApi &&
          (erreur.statut === 0 || erreur.statut === 503),
        retryDelay: (essai) => 500 * 2 ** essai,
      },
      mutations: { retry: false },
    },
  });
}

export type OptionsLecture = {
  parametres?: ParametresApi;
  /** `false` suspend la lecture (ex. filtre obligatoire non choisi). */
  actif?: boolean;
  /**
   * Durée, en millisecondes, pendant laquelle ouvrir un écran ne relit pas la
   * ressource. Zéro par défaut : à réserver à ce qui change rarement.
   */
  fraicheur?: number;
  /** Relit périodiquement, en millisecondes (suivi d'une tâche de fond). */
  intervalle?: number | false;
  /** Garde la page précédente affichée pendant le chargement de la suivante. */
  garderPrecedent?: boolean;
};

/**
 * Lit une ressource. `chemin` à `null` suspend la lecture.
 *
 * Un écran qui s'ouvre affiche aussitôt ce qui est en cache, puis relit : une
 * caisse ou un appel tenus à plusieurs ne doivent pas montrer un état ancien.
 *
 * @example
 * const eleves = useLecture<PageEleves>("/students", {
 *   parametres: { q, page }, garderPrecedent: true,
 * });
 */
export function useLecture<T>(
  chemin: string | null,
  options: OptionsLecture = {},
): UseQueryResult<T, ErreurApi> {
  const { parametres, actif = true, fraicheur = 0, intervalle } = options;
  return useQuery<T, ErreurApi>({
    queryKey: cleLecture(chemin ?? "", parametres),
    enabled: actif && chemin !== null,
    staleTime: fraicheur,
    refetchInterval: intervalle,
    placeholderData: options.garderPrecedent ? keepPreviousData : undefined,
    queryFn: async ({ signal }) => {
      const resultat = await appelApi<T>("GET", chemin ?? "", {
        parametres,
        signal,
      });
      if (!resultat.ok) throw new ErreurApi(resultat);
      return resultat.donnees;
    },
  });
}

/** Relit toutes les lectures dont le chemin commence par un des préfixes. */
export function useInvalider(): (...prefixes: string[]) => Promise<void> {
  const client = useQueryClient();
  return React.useCallback(
    async (...prefixes) => {
      const cibles = prefixes.map(normaliser);
      await client.invalidateQueries({
        predicate: ({ queryKey }) => {
          const chemin = queryKey[1];
          return (
            queryKey[0] === RACINE &&
            typeof chemin === "string" &&
            cibles.some(
              (cible) => chemin === cible || chemin.startsWith(`${cible}/`),
            )
          );
        },
      });
    },
    [client],
  );
}

export type OptionsEcriture<TCorps, TReponse> = {
  methode?: Exclude<MethodeApi, "GET">;
  /** Chemin fixe, ou calculé à partir des variables de l'appel. */
  chemin: string | ((variables: TCorps) => string);
  /** Corps envoyé ; par défaut, les variables elles-mêmes. */
  corps?: (variables: TCorps) => unknown;
  /** Préfixes de chemin à relire après succès (ex. `["/students"]`). */
  invalide?: string[];
  /** Message de succès affiché en notification. */
  succes?: string | ((reponse: TReponse, variables: TCorps) => string);
  /** Envoie une clé d'idempotence : obligatoire pour un paiement. */
  idempotente?: boolean;
  ifMatch?: (variables: TCorps) => string | undefined;
  apresSucces?: (reponse: TReponse, variables: TCorps) => void;
};

/**
 * Écrit une ressource, puis relit les listes concernées. L'erreur est rendue
 * par `mutation.error` : à afficher dans l'écran, jamais en silence.
 *
 * @example
 * const creer = useEcriture<SaisieEleve, Eleve>({
 *   chemin: "/students", invalide: ["/students"], succes: "Élève créé.",
 * });
 * creer.mutate(saisie);
 */
export function useEcriture<TCorps = void, TReponse = unknown>(
  options: OptionsEcriture<TCorps, TReponse>,
): UseMutationResult<TReponse, ErreurApi, TCorps> {
  const invalider = useInvalider();
  // Une même saisie renvoyée après une coupure garde sa clé : l'API reconnaît
  // le doublon. Une saisie modifiée, ou déjà jugée par l'API, en change.
  const tentative = React.useRef<{ empreinte: string; cle: string } | null>(
    null,
  );

  return useMutation<TReponse, ErreurApi, TCorps>({
    mutationFn: async (variables) => {
      const chemin =
        typeof options.chemin === "function"
          ? options.chemin(variables)
          : options.chemin;
      const corps = options.corps ? options.corps(variables) : variables;
      const appel: OptionsAppel = {
        corps,
        ifMatch: options.ifMatch?.(variables),
      };
      if (options.idempotente) {
        const empreinte = `${chemin}\n${JSON.stringify(corps) ?? ""}`;
        if (tentative.current?.empreinte !== empreinte) {
          tentative.current = { empreinte, cle: nouvelIdentifiant() };
        }
        appel.cleIdempotence = tentative.current.cle;
      }
      const resultat = await appelApi<TReponse>(
        options.methode ?? "POST",
        chemin,
        appel,
      );
      const issueConnue =
        resultat.ok || (resultat.statut >= 400 && resultat.statut < 500);
      if (issueConnue) tentative.current = null;
      if (!resultat.ok) throw new ErreurApi(resultat);
      return resultat.donnees;
    },
    onSuccess: async (reponse, variables) => {
      const { succes } = options;
      if (succes) {
        toast.success(
          typeof succes === "function" ? succes(reponse, variables) : succes,
        );
      }
      options.apresSucces?.(reponse, variables);
      if (options.invalide?.length) await invalider(...options.invalide);
    },
  });
}
