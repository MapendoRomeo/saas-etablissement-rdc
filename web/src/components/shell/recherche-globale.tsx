"use client";

/**
 * Recherche globale (Ctrl K) : écrans, élèves, classes et factures que
 * l'utilisateur a le droit de voir. L'API applique son périmètre ; rien n'est
 * cherché avant deux caractères.
 */

import * as React from "react";
import { useRouter } from "next/navigation";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { Search } from "lucide-react";
import { ContenuModal, DialogOverlay } from "@/components/ui/dialog";
import type { ParametresApi } from "@/lib/api/client";
import { useLecture } from "@/lib/api/requetes";
import { navigationVisible, pageExiste } from "@/lib/navigation/plan";
import { usePermissions, useSession } from "@/lib/session/session";
import { cn } from "@/lib/utils";

const DELAI_MS = 250;
const MINIMUM = 2;

type Resultat = { href: string; titre: string; detail?: string };
type Groupe = {
  titre: string;
  resultats: Resultat[];
  attente?: boolean;
  /** Présent si la lecture a échoué : la relance. */
  relancer?: () => void;
};

type EleveTrouve = {
  id: string;
  display_name: string;
  matricule: string;
  class: { display_name: string } | null;
};
type ClasseTrouvee = {
  id: string;
  display_name: string;
  student_count?: number;
};
type FactureTrouvee = {
  id: string;
  number: string | null;
  student: { display_name: string };
};

function normaliser(texte: string): string {
  return texte.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Cherche dans une ressource si l'écran existe et si la lecture est permise. */
function useSource<T>(
  options: { chemin: string; ecran: string; permission: string },
  q: string,
  versResultat: (element: T) => Resultat,
  parametres?: ParametresApi,
): Omit<Groupe, "titre"> {
  const { peut } = usePermissions();
  const ouverte =
    q.length >= MINIMUM && peut(options.permission) && pageExiste(options.ecran);
  const lecture = useLecture<{ items: T[] }>(ouverte ? options.chemin : null, {
    parametres: { page_size: 5, ...parametres, q },
    garderPrecedent: true,
  });
  if (!ouverte) return { resultats: [] };
  return {
    resultats: (lecture.data?.items ?? []).slice(0, 5).map(versResultat),
    attente: lecture.isPending || lecture.isPlaceholderData,
    relancer: lecture.isError ? () => void lecture.refetch() : undefined,
  };
}

function useGroupes(texte: string, q: string): Groupe[] {
  const session = useSession();
  const cherche = normaliser(texte.trim());
  const ecrans = navigationVisible(session)
    .flatMap((section) =>
      section.entrees.map((entree) => ({
        href: entree.href,
        titre: entree.libelle,
        detail:
          section.libelle === entree.libelle ? undefined : section.libelle,
      })),
    )
    .filter(
      ({ titre, detail }) =>
        cherche === "" ||
        normaliser(`${titre} ${detail ?? ""}`).includes(cherche),
    );
  const eleves = useSource<EleveTrouve>(
    { chemin: "/students", ecran: "/eleves/[id]", permission: "student.read" },
    q,
    (eleve) => ({
      href: `/eleves/${eleve.id}`,
      titre: eleve.display_name,
      detail: [eleve.matricule, eleve.class?.display_name]
        .filter(Boolean)
        .join(" · "),
    }),
  );
  const classes = useSource<ClasseTrouvee>(
    {
      chemin: "/academics/classes",
      ecran: "/scolarite/classes/[id]",
      permission: "academic.class.read",
    },
    q,
    (classe) => ({
      href: `/scolarite/classes/${classe.id}`,
      titre: classe.display_name,
      detail:
        classe.student_count === undefined
          ? undefined
          : `${classe.student_count} élève${classe.student_count > 1 ? "s" : ""}`,
    }),
  );
  const factures = useSource<FactureTrouvee>(
    {
      chemin: "/finance/invoices",
      ecran: "/finances/factures/[id]",
      permission: "invoice.read",
    },
    q,
    (facture) => ({
      href: `/finances/factures/${facture.id}`,
      titre: facture.number ?? "Brouillon",
      detail: facture.student.display_name,
    }),
  );
  return [
    { titre: "Élèves", ...eleves },
    { titre: "Classes", ...classes },
    { titre: "Factures", ...factures },
    { titre: "Écrans", resultats: ecrans },
  ];
}

/** Ce que la recherche a à dire : en cours, incomplète, vide, ou un nombre. */
function etatRecherche(
  groupes: readonly Groupe[],
  { nombre, q, attente }: { nombre: number; q: string; attente: boolean },
): string {
  if (attente) return "Recherche en cours…";
  const echecs = groupes
    .filter(({ relancer }) => relancer)
    .map(({ titre }) => titre.toLowerCase());
  if (echecs.length > 0) {
    return `La recherche n'a pas abouti pour : ${echecs.join(", ")}.`;
  }
  if (nombre === 0) {
    return `Aucun résultat pour « ${q} ». Vérifiez l'orthographe.`;
  }
  return `${nombre} résultat${nombre > 1 ? "s" : ""}`;
}

function Panneau({ surFermeture }: { surFermeture: () => void }) {
  const router = useRouter();
  const idListe = React.useId();
  const [texte, setTexte] = React.useState("");
  const [q, setQ] = React.useState("");
  const [position, setPosition] = React.useState(0);
  React.useEffect(() => {
    const minuterie = setTimeout(() => setQ(texte.trim()), DELAI_MS);
    return () => clearTimeout(minuterie);
  }, [texte]);

  const sources = useGroupes(texte, q);
  const groupes = sources.filter(({ resultats }) => resultats.length > 0);
  const resultats = groupes.flatMap((groupe) => groupe.resultats);
  const attente =
    sources.some((source) => source.attente) ||
    (texte.trim() !== q && texte.trim().length >= MINIMUM);
  const incomplete = !attente && sources.some(({ relancer }) => relancer);
  // Les flèches parcourent les groupes à la suite.
  const rangs = new Map(resultats.map((resultat, rang) => [resultat, rang]));
  const actif = Math.min(position, resultats.length - 1);

  function ouvrir(resultat: Resultat) {
    surFermeture();
    router.push(resultat.href);
  }

  function clavier(evenement: React.KeyboardEvent) {
    if (evenement.key === "ArrowDown" || evenement.key === "ArrowUp") {
      evenement.preventDefault();
      const pas = evenement.key === "ArrowDown" ? 1 : -1;
      const total = resultats.length;
      if (total > 0) setPosition((actif + pas + total) % total);
    } else if (evenement.key === "Enter" && resultats[actif]) {
      evenement.preventDefault();
      ouvrir(resultats[actif]);
    }
  }

  return (
    <>
      <div className="flex items-center gap-3 border-b border-separateur px-5">
        <Search
          aria-hidden="true"
          strokeWidth={1.75}
          className="size-5 shrink-0 text-texte-3"
        />
        <input
          // La recherche s'ouvre pour écrire : le focus y va d'emblée.
          autoFocus
          type="text"
          role="combobox"
          aria-label="Rechercher un élève, une classe, une facture ou un écran"
          aria-expanded={resultats.length > 0}
          aria-controls={idListe}
          aria-autocomplete="list"
          aria-activedescendant={actif >= 0 ? `${idListe}-${actif}` : undefined}
          autoComplete="off"
          placeholder="Élève, classe, facture, écran…"
          value={texte}
          onChange={(evenement) => {
            setTexte(evenement.target.value);
            setPosition(0);
          }}
          onKeyDown={clavier}
          className="h-16 min-w-0 flex-1 bg-transparent text-body-lg outline-none placeholder:text-texte-3"
        />
      </div>
      <div className="max-h-[min(24rem,60dvh)] overflow-y-auto p-2">
        <div id={idListe} role="listbox" aria-label="Résultats">
          {groupes.map((groupe) => (
            <div key={groupe.titre} role="group" aria-label={groupe.titre}>
              <p
                aria-hidden="true"
                className="px-3 pt-2 pb-1 text-micro font-semibold text-texte-2"
              >
                {groupe.titre}
              </p>
              {groupe.resultats.map((resultat) => {
                const index = rangs.get(resultat) ?? 0;
                return (
                  <div
                    key={resultat.href}
                    id={`${idListe}-${index}`}
                    role="option"
                    aria-selected={index === actif}
                    ref={(noeud) => {
                      if (index === actif) {
                        noeud?.scrollIntoView({ block: "nearest" });
                      }
                    }}
                    onMouseMove={() => setPosition(index)}
                    onClick={() => ouvrir(resultat)}
                    className={cn(
                      "flex min-h-11 cursor-pointer items-center justify-between gap-3 rounded-lg px-3 py-1.5 text-small",
                      index === actif && "trait-actif bg-selection",
                    )}
                  >
                    <span className="truncate font-medium">
                      {resultat.titre}
                    </span>
                    {resultat.detail ? (
                      <span className="shrink-0 text-caption text-texte-2">
                        {resultat.detail}
                      </span>
                    ) : null}
                  </div>
                );
              })}
            </div>
          ))}
        </div>
        <div
          className={
            resultats.length === 0 || incomplete
              ? "flex flex-wrap items-center justify-center gap-x-2 px-3 py-6 text-small text-texte-2"
              : "sr-only"
          }
        >
          <p role="status">
            {etatRecherche(sources, { nombre: resultats.length, q, attente })}
          </p>
          {incomplete ? (
            <button
              type="button"
              onClick={() =>
                sources.forEach(({ relancer }) => relancer?.())
              }
              className="min-h-11 rounded-md font-semibold text-action underline underline-offset-3"
            >
              Réessayer
            </button>
          ) : null}
        </div>
      </div>
    </>
  );
}

export function RechercheGlobale({ className }: { className?: string }) {
  const [ouverte, setOuverte] = React.useState(false);

  React.useEffect(() => {
    const raccourci = (evenement: KeyboardEvent) => {
      if (
        evenement.key.toLowerCase() !== "k" ||
        !(evenement.ctrlKey || evenement.metaKey) ||
        evenement.altKey ||
        evenement.shiftKey
      ) {
        return;
      }
      evenement.preventDefault();
      setOuverte((actuelle) => !actuelle);
    };
    window.addEventListener("keydown", raccourci);
    return () => window.removeEventListener("keydown", raccourci);
  }, []);

  return (
    <DialogPrimitive.Root open={ouverte} onOpenChange={setOuverte}>
      <DialogPrimitive.Trigger
        aria-keyshortcuts="Control+K Meta+K"
        className={cn(
          // Entre 768 et 1023 px, l'école et le titre rappelé ont besoin de la place.
          "inline-flex h-11 w-11 items-center justify-center gap-2 rounded-full text-texte-2 transition-[color,box-shadow] hover:text-texte-1 md:h-10 md:w-48 md:justify-start md:bg-selection-nav md:px-3.5 md:shadow-posee md:hover:shadow-menu lg:w-72 pointer-coarse:h-11",
          className,
        )}
      >
        <Search
          aria-hidden="true"
          strokeWidth={1.75}
          className="size-5 shrink-0 max-md:text-texte-2 md:size-4.5"
        />
        <span className="flex-1 text-left text-small max-md:sr-only">
          Rechercher
        </span>
        <kbd
          aria-hidden="true"
          className="hidden rounded-full bg-structure px-2 py-0.5 font-sans text-micro md:inline"
        >
          Ctrl K
        </kbd>
      </DialogPrimitive.Trigger>
      <DialogPrimitive.Portal>
        <DialogOverlay />
        <ContenuModal
          aria-describedby={undefined}
          className="fixed top-[10dvh] left-1/2 z-50 w-[calc(100vw-2rem)] max-w-150 -translate-x-1/2 overflow-hidden rounded-feuille bg-eleve text-texte-1 shadow-dialogue outline-none data-[state=open]:animate-recherche"
        >
          <DialogPrimitive.Title className="sr-only">
            Recherche
          </DialogPrimitive.Title>
          <Panneau surFermeture={() => setOuverte(false)} />
        </ContenuModal>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
