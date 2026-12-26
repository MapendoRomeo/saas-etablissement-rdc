"use client";

/**
 * Choix dans une longue liste, avec recherche (élève, enseignant, matière…).
 * Motif ARIA « combobox » : le focus reste dans le champ, les flèches
 * parcourent les résultats, Entrée choisit, Échap referme.
 */

import * as React from "react";
import * as PopoverPrimitive from "@radix-ui/react-popover";
import { ChevronsUpDown, X } from "lucide-react";
import { Input } from "@/components/ui/input";
import type { ParametresApi } from "@/lib/api/client";
import { useLecture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

const DELAI_MS = 250;
/** Au-delà, la liste est coupée, et elle le dit. */
const OPTIONS_AFFICHEES = 300;

/** Compare sans accents ni casse, comme la recherche de l'API. */
function normaliser(texte: string): string {
  return texte
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase();
}

type Affichage<T> = {
  cleDe: (element: T) => string;
  libelleDe: (element: T) => string;
  /** Précision qui distingue deux homonymes : matricule, classe… */
  detailDe?: (element: T) => string | null | undefined;
};

type Source<T> =
  /** Liste déjà chargée, filtrée ici. */
  | { options: readonly T[]; chemin?: undefined; parametres?: undefined }
  /** Recherche par l'API : `chemin?q=…` rend `{ items: T[] }`. */
  | { options?: undefined; chemin: string; parametres?: ParametresApi };

export type SelecteurRechercheProps<T> = Affichage<T> &
  Source<T> & {
    valeur: T | null;
    surChangement: (element: T | null) => void;
    invite?: string;
    aucun?: string;
    id?: string;
    name?: string;
    disabled?: boolean;
    onBlur?: () => void;
    ref?: React.Ref<HTMLInputElement>;
    "aria-label"?: string;
    "aria-invalid"?: true;
    "aria-describedby"?: string;
    "aria-required"?: true;
    className?: string;
  };

export function SelecteurRecherche<T>({
  options,
  chemin,
  parametres,
  cleDe,
  libelleDe,
  detailDe,
  valeur,
  surChangement,
  invite = "Rechercher…",
  aucun = "Aucun résultat.",
  disabled = false,
  onBlur,
  className,
  ...champ
}: SelecteurRechercheProps<T>) {
  const idListe = React.useId();
  const [ouvert, setOuvert] = React.useState(false);
  const [texte, setTexte] = React.useState("");
  const [requete, setRequete] = React.useState("");
  const [position, setPosition] = React.useState(0);

  React.useEffect(() => {
    const minuterie = setTimeout(() => setRequete(texte.trim()), DELAI_MS);
    return () => clearTimeout(minuterie);
  }, [texte]);

  const lecture = useLecture<{ items: T[]; total?: number }>(
    ouvert && chemin ? chemin : null,
    {
      parametres: { page_size: 20, ...parametres, q: requete },
      garderPrecedent: true,
    },
  );

  const trouves = React.useMemo(() => {
    if (!options) return lecture.data?.items ?? [];
    const cherche = normaliser(texte.trim());
    if (!cherche) return options;
    return options.filter((option) =>
      normaliser(`${libelleDe(option)} ${detailDe?.(option) ?? ""}`).includes(
        cherche,
      ),
    );
  }, [options, lecture.data, texte, libelleDe, detailDe]);
  const resultats = trouves.slice(0, OPTIONS_AFFICHEES);
  // L'API ne rend qu'une page : son total dit ce qui n'est pas montré.
  const total = (!options && lecture.data?.total) || trouves.length;
  // Avant la réponse, la liste montre encore la recherche précédente : Entrée y
  // prendrait la mauvaise personne.
  const enAttente =
    Boolean(chemin) &&
    (requete !== texte.trim() || lecture.isPending || lecture.isPlaceholderData);

  const actif = Math.min(position, resultats.length - 1);
  const libelleChoisi = valeur ? libelleDe(valeur) : "";

  function fermer() {
    setOuvert(false);
    setTexte("");
    setPosition(0);
  }

  function choisir(element: T) {
    surChangement(element);
    fermer();
  }

  function clavier(evenement: React.KeyboardEvent<HTMLInputElement>) {
    switch (evenement.key) {
      case "ArrowDown":
      case "ArrowUp": {
        evenement.preventDefault();
        if (!ouvert) {
          setOuvert(true);
          return;
        }
        const pas = evenement.key === "ArrowDown" ? 1 : -1;
        const nombre = resultats.length;
        if (nombre > 0) setPosition((actif + pas + nombre) % nombre);
        return;
      }
      case "Enter":
        if (ouvert && (enAttente || resultats[actif])) {
          // Choisir ne doit pas soumettre le formulaire.
          evenement.preventDefault();
          if (!enAttente && resultats[actif]) choisir(resultats[actif]);
        }
        return;
      case "Escape":
        if (ouvert) {
          // Referme la liste, pas la modale qui la contient.
          evenement.preventDefault();
          evenement.stopPropagation();
          fermer();
        }
        return;
    }
  }

  const enCours = Boolean(chemin) && lecture.isFetching && !lecture.data;
  const message = lecture.error
    ? lecture.error.message
    : enCours
      ? "Recherche…"
      : resultats.length === 0
        ? aucun
        : resultats.length < total
          ? `${resultats.length} premiers sur ${total} : précisez votre recherche.`
          : null;

  return (
    <PopoverPrimitive.Root
      open={ouvert}
      onOpenChange={(suivant) => (suivant ? setOuvert(true) : fermer())}
    >
      <PopoverPrimitive.Anchor asChild>
        <div className={cn("relative", className)}>
          <Input
            {...champ}
            role="combobox"
            aria-expanded={ouvert}
            aria-controls={idListe}
            aria-autocomplete="list"
            aria-activedescendant={
              ouvert && actif >= 0 ? `${idListe}-${actif}` : undefined
            }
            autoComplete="off"
            disabled={disabled}
            placeholder={invite}
            value={ouvert ? texte : libelleChoisi}
            onChange={(evenement) => {
              setTexte(evenement.target.value);
              setPosition(0);
              setOuvert(true);
            }}
            onClick={() => setOuvert(true)}
            onKeyDown={clavier}
            onBlur={() => {
              fermer();
              onBlur?.();
            }}
            className={valeur && !disabled ? "pr-18" : "pr-9"}
          />
          {valeur && !disabled ? (
            <button
              type="button"
              aria-label="Effacer le choix"
              onMouseDown={(evenement) => evenement.preventDefault()}
              onClick={(evenement) => {
                surChangement(null);
                // La croix disparaît : le focus revient au champ.
                evenement.currentTarget.parentElement
                  ?.querySelector("input")
                  ?.focus();
              }}
              className="absolute inset-y-0 right-8 inline-flex w-9 items-center justify-center rounded-full text-texte-3 hover:text-texte-1"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          ) : null}
          <ChevronsUpDown
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 right-3.5 size-4 -translate-y-1/2 text-texte-3"
          />
        </div>
      </PopoverPrimitive.Anchor>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          align="start"
          sideOffset={6}
          collisionPadding={8}
          // Le focus reste dans le champ : c'est lui qui pilote la liste.
          onOpenAutoFocus={(evenement) => evenement.preventDefault()}
          onCloseAutoFocus={(evenement) => evenement.preventDefault()}
          onInteractOutside={(evenement) => evenement.preventDefault()}
          onMouseDown={(evenement) => evenement.preventDefault()}
          className="z-50 max-h-[min(20rem,var(--radix-popover-content-available-height))] w-(--radix-popover-trigger-width) min-w-64 origin-(--radix-popover-content-transform-origin) overflow-y-auto rounded-lg bg-eleve p-1.5 text-texte-1 shadow-menu outline-none data-[state=closed]:animate-disparition data-[state=open]:animate-apparition"
        >
          <ul id={idListe} role="listbox" aria-label="Résultats">
            {resultats.map((element, index) => {
              const cle = cleDe(element);
              const detail = detailDe?.(element);
              return (
                <li
                  key={cle}
                  id={`${idListe}-${index}`}
                  role="option"
                  aria-selected={valeur !== null && cleDe(valeur) === cle}
                  ref={(noeud) => {
                    if (index === actif) noeud?.scrollIntoView({ block: "nearest" });
                  }}
                  onMouseMove={() => setPosition(index)}
                  onClick={() => choisir(element)}
                  className={cn(
                    "flex min-h-11 cursor-pointer flex-col justify-center rounded-md px-3 py-1.5 text-small aria-selected:bg-selection aria-selected:font-semibold md:min-h-10 pointer-coarse:min-h-11",
                    index === actif && "trait-actif bg-survol",
                  )}
                >
                  <span>{libelleDe(element)}</span>
                  {detail ? (
                    <span className="text-caption font-normal text-texte-2">
                      {detail}
                    </span>
                  ) : null}
                </li>
              );
            })}
          </ul>
          <p
            role="status"
            className={cn(
              "px-3 text-small text-texte-2",
              message ? "py-2" : "sr-only",
            )}
          >
            {message ??
              `${resultats.length} résultat${resultats.length > 1 ? "s" : ""}`}
          </p>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}
