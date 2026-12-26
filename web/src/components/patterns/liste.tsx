"use client";

/**
 * Liste paginée par le serveur : recherche, filtres, tri et page vivent dans
 * l'URL, donc survivent au retour arrière et se partagent.
 */

import * as React from "react";
import { useSearchParams } from "next/navigation";
import { ChevronLeft, ChevronRight, Search, X } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { RelectureEchouee } from "@/components/patterns/etat-lecture";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import {
  Tableau,
  type TableauProps,
  type TriTableau,
} from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
} from "@/components/ui/select";
import type { ParametresApi } from "@/lib/api/client";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { remplacerParametres } from "@/lib/navigation/url";
import { cn } from "@/lib/utils";

const DELAI_RECHERCHE_MS = 300;
const TOUS = "__tous__";

export type OptionsListe = {
  /** Clés de filtre lues dans l'URL et envoyées telles quelles à l'API. */
  filtres?: readonly string[];
  /** Paramètres fixes (année, classe…), absents de l'URL. */
  parametres?: ParametresApi;
  parPage?: number;
  /** Tri initial, ex. `{ cle: "last_name", sens: "asc" }`. */
  tri?: TriTableau;
  /** `false` suspend la lecture. */
  actif?: boolean;
};

/** Lit une page de `chemin` selon l'URL courante. */
export function useListe<T>(chemin: string | null, options: OptionsListe = {}) {
  const { filtres = [], parametres, parPage = 25, actif } = options;
  const recherche = useSearchParams();

  const page = Math.max(1, Number(recherche.get("page")) || 1);
  const q = recherche.get("q") ?? "";
  const valeurs = Object.fromEntries(
    filtres.map((cle) => [cle, recherche.get(cle) ?? ""]),
  );
  const triBrut = recherche.get("sort");
  const tri: TriTableau | null = triBrut
    ? {
        cle: triBrut.replace(/^-/, ""),
        sens: triBrut.startsWith("-") ? "desc" : "asc",
      }
    : (options.tri ?? null);

  const lecture = useLecture<PageApi<T>>(chemin, {
    actif,
    garderPrecedent: true,
    parametres: {
      ...parametres,
      ...valeurs,
      q,
      sort: tri ? `${tri.sens === "desc" ? "-" : ""}${tri.cle}` : undefined,
      page,
      page_size: parPage,
    },
  });

  // Une liste qui raccourcit peut laisser l'adresse sur une page vide, sans
  // pagination pour en sortir : on revient à la dernière.
  const total = lecture.isPlaceholderData ? undefined : lecture.data?.total;
  React.useEffect(() => {
    if (total === undefined) return;
    const derniere = Math.max(1, Math.ceil(total / parPage));
    if (page > derniere) {
      remplacerParametres({ page: derniere > 1 ? String(derniere) : null });
    }
  }, [total, page, parPage]);

  /** Change l'URL ; hors changement de page, repart de la première. */
  const modifier = React.useCallback(
    (changements: Record<string, string | null>) =>
      remplacerParametres({ page: null, ...changements }),
    [],
  );

  return {
    lecture,
    page,
    parPage,
    q,
    valeurs,
    tri,
    modifier,
    filtree: q !== "" || Object.values(valeurs).some((v) => v !== ""),
    effacer: () =>
      modifier({ q: null, ...Object.fromEntries(filtres.map((c) => [c, null])) }),
    trier: (cle: string) =>
      modifier({
        sort: tri?.cle === cle && tri.sens === "asc" ? `-${cle}` : cle,
      }),
  };
}

export type ListeServeur<T> = ReturnType<typeof useListe<T>>;

/** Champ de recherche ; attend une pause de frappe avant d'interroger. */
export function ChampRechercheListe({
  valeur,
  surChangement,
  invite,
  className,
}: {
  valeur: string;
  surChangement: (valeur: string) => void;
  invite: string;
  className?: string;
}) {
  const [saisie, setSaisie] = React.useState(valeur);
  const [connue, setConnue] = React.useState(valeur);
  // `valeur` revient de l'URL avec retard (transition React), parfois après
  // d'autres frappes. On note les recherches envoyées pour ne pas prendre leur
  // écho pour un changement extérieur, ce qui effacerait des lettres.
  const [envoyees, setEnvoyees] = React.useState<readonly string[]>([]);
  if (connue !== valeur) {
    setConnue(valeur);
    const echo = envoyees.indexOf(valeur);
    if (echo >= 0) {
      setEnvoyees(envoyees.slice(echo + 1));
    } else {
      // Filtres effacés ou lien suivi : la saisie s'aligne.
      setEnvoyees([]);
      setSaisie(valeur);
    }
  }
  const derniere = envoyees.at(-1) ?? connue;
  React.useEffect(() => {
    const q = saisie.trim();
    if (q === derniere) return;
    const minuterie = setTimeout(() => {
      setEnvoyees((avant) => [...avant, q]);
      surChangement(q);
    }, DELAI_RECHERCHE_MS);
    return () => clearTimeout(minuterie);
  }, [saisie, derniere, surChangement]);

  return (
    <div className={cn("relative w-full md:w-70", className)}>
      <Search
        aria-hidden="true"
        strokeWidth={1.9}
        className="pointer-events-none absolute top-1/2 left-4 size-4.5 -translate-y-1/2 text-texte-3"
      />
      <Input
        type="search"
        value={saisie}
        onChange={(evenement) => setSaisie(evenement.target.value)}
        placeholder={invite}
        aria-label={invite}
        className="rounded-full border-transparent bg-structure pr-4 pl-11 text-small hover:border-transparent hover:bg-survol focus-visible:bg-fond md:h-10"
      />
    </div>
  );
}

export type FiltreListe = {
  /** Paramètre de l'API et de l'URL. */
  cle: string;
  libelle: string;
  options: readonly { valeur: string; libelle: string }[];
};

/**
 * Filtre en capsule : « Statut » au repos ; une fois choisi, « Statut : actif »
 * à l'encre, avec une croix pour le retirer.
 */
export function MenuFiltre({
  filtre,
  valeur,
  surChangement,
}: {
  filtre: FiltreListe;
  valeur: string;
  surChangement: (valeur: string | null) => void;
}) {
  const choisie = filtre.options.find((option) => option.valeur === valeur);
  const declencheur = React.useRef<HTMLButtonElement>(null);
  return (
    <div className="relative inline-flex max-w-full">
      <Select
        value={valeur || TOUS}
        onValueChange={(v) => surChangement(v === TOUS ? null : v)}
      >
        <SelectTrigger
          ref={declencheur}
          aria-label={filtre.libelle}
          className={cn(
            "w-auto max-w-full gap-1.5 rounded-full border-transparent bg-survol pr-3.5 pl-4 hover:border-transparent hover:bg-selection md:h-10",
            choisie &&
              "bg-encre pr-11 text-sur-encre hover:bg-encre focus-visible:outline-3 focus-visible:-outline-offset-3 focus-visible:outline-sur-encre [&>svg]:hidden",
          )}
        >
          <span className="truncate text-small font-medium">
            {filtre.libelle}
            {choisie ? (
              <span className="font-semibold"> : {choisie.libelle}</span>
            ) : null}
          </span>
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={TOUS}>Tous</SelectItem>
          {filtre.options.map((option) => (
            <SelectItem key={option.valeur} value={option.valeur}>
              {option.libelle}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {choisie ? (
        <button
          type="button"
          aria-label={`Retirer le filtre ${filtre.libelle}`}
          onClick={() => {
            surChangement(null);
            // La croix disparaît : le focus revient au filtre.
            declencheur.current?.focus();
          }}
          className="group/retirer absolute inset-y-0 right-0 inline-flex w-11 items-center justify-center rounded-full text-sur-encre focus-visible:-outline-offset-3 focus-visible:outline-sur-encre"
        >
          <span className="inline-flex size-6 items-center justify-center rounded-full bg-sur-encre/15 transition-colors group-hover/retirer:bg-sur-encre/30">
            <X aria-hidden="true" strokeWidth={2.25} className="size-3.5" />
          </span>
        </button>
      ) : null}
    </div>
  );
}

export type NomEntite = { singulier: string; pluriel: string };

export type TableauListeProps<T> = Omit<
  TableauProps<T>,
  "lignes" | "tri" | "surTri"
> & {
  liste: ListeServeur<T>;
  /** Pour le décompte et les messages, ex. élève / élèves. */
  entite: NomEntite;
  /** Invite de recherche ; absente, la liste n'a pas de recherche. */
  recherche?: string;
  /** Trois au plus. */
  filtres?: readonly FiltreListe[];
  /** Affiché quand il n'existe encore aucun élément. */
  vide?: React.ReactNode;
  /** Commandes à droite de la barre (export…). */
  commandes?: React.ReactNode;
};

/** Liste complète : barre de filtres, états, tableau et pagination. */
export function TableauListe<T>({
  liste,
  entite,
  recherche,
  filtres = [],
  vide,
  commandes,
  ...tableau
}: TableauListeProps<T>) {
  const { lecture, modifier } = liste;
  const total = lecture.data?.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / liste.parPage));
  const nombre = new Intl.NumberFormat("fr-FR").format(total);
  const chercher = React.useCallback(
    (q: string) => modifier({ q: q || null }),
    [modifier],
  );
  const sansDonnees = lecture.data?.items.length === 0;
  const aucun = sansDonnees && !liste.filtree && liste.page === 1;

  if (aucun && vide) return vide;

  return (
    <div className="flex flex-col gap-4">
      {recherche || filtres.length > 0 || commandes ? (
        <div className="flex flex-wrap items-center gap-2">
          <p
            role="status"
            // Largeur réservée : la recherche ne bouge pas quand le nombre arrive.
            className="mr-1.5 min-h-5 min-w-22 shrink-0 text-small font-semibold text-texte-1 tabular max-md:basis-full"
          >
            {lecture.data
              ? `${nombre} ${total > 1 ? entite.pluriel : entite.singulier}`
              : ""}
            {lecture.isFetching && lecture.data ? " · mise à jour…" : ""}
          </p>
          {recherche ? (
            <ChampRechercheListe
              valeur={liste.q}
              surChangement={chercher}
              invite={recherche}
            />
          ) : null}
          {filtres.map((filtre) => (
            <MenuFiltre
              key={filtre.cle}
              filtre={filtre}
              valeur={liste.valeurs[filtre.cle] ?? ""}
              surChangement={(valeur) => modifier({ [filtre.cle]: valeur })}
            />
          ))}
          {liste.filtree ? (
            <Button variant="ghost" onClick={liste.effacer}>
              Effacer
            </Button>
          ) : null}
          {commandes ? (
            <div className="flex items-center gap-2 md:ml-auto">{commandes}</div>
          ) : null}
        </div>
      ) : null}

      <RelectureEchouee lecture={lecture} />
      {lecture.error && !lecture.data ? (
        <ErrorState
          title="La liste n'a pas pu être chargée."
          description={lecture.error.message}
          requestId={lecture.error.requestId}
          onRetry={
            lecture.error.statut === 403
              ? undefined
              : () => void lecture.refetch()
          }
        />
      ) : !lecture.data ? (
        <SkeletonTable rows={8} columns={tableau.colonnes.length} />
      ) : sansDonnees ? (
        <EmptyState
          title={
            liste.q
              ? `Aucun résultat pour « ${liste.q} »`
              : liste.filtree
                ? "Aucun résultat ne correspond aux filtres."
                : "Aucun élément à afficher."
          }
          description={liste.q ? "Vérifiez l'orthographe." : undefined}
          action={
            liste.filtree ? (
              <Button variant="secondary" onClick={liste.effacer}>
                Effacer les filtres
              </Button>
            ) : undefined
          }
        />
      ) : (
        <Tableau
          {...tableau}
          lignes={lecture.data.items}
          tri={liste.tri}
          surTri={liste.trier}
        />
      )}

      {pages > 1 ? (
        <nav
          aria-label="Pagination"
          className="flex items-center justify-end gap-1"
        >
          <span className="mr-2 text-small text-texte-2 tabular">
            Page {liste.page} sur {pages}
          </span>
          <Button
            variant="ghost"
            size="icone"
            className="text-texte-1"
            disabled={liste.page <= 1}
            onClick={() => modifier({ page: String(liste.page - 1) })}
          >
            <ChevronLeft aria-hidden="true" className="size-5" />
            <span className="sr-only">Précédent</span>
          </Button>
          <Button
            variant="ghost"
            size="icone"
            className="text-texte-1"
            disabled={liste.page >= pages}
            onClick={() => modifier({ page: String(liste.page + 1) })}
          >
            <ChevronRight aria-hidden="true" className="size-5" />
            <span className="sr-only">Suivant</span>
          </Button>
        </nav>
      ) : null}
    </div>
  );
}
