"use client";

/**
 * Nommer et choisir ce que vise une portée (US-03-03, US-03-06). L'API ne parle
 * que par identifiants : ici ils deviennent des noms, et aucun n'est jamais
 * affiché ni demandé.
 */

import * as React from "react";
import { X } from "lucide-react";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import type { Classe, Structure } from "@/features/academic/types";
import { useLecture } from "@/lib/api/requetes";
import {
  LIBELLES_TOUT_TYPE,
  LIBELLES_TYPE_PORTEE,
  clePortee,
  trierPortees,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";
import { useAnnee, usePermissions } from "@/lib/session";

/** Une structure d'école change rarement : un écran de rôles la lit une fois. */
const FRAICHEUR_MS = 5 * 60_000;

type Campus = { id: string; name: string; active: boolean };
type Cible = { id: string; nom: string; actif: boolean; precision?: string };

/** Libellé du champ qui choisit l'entité visée. */
export const LIBELLES_CIBLE: Record<TypePortee, string> = {
  school: "École visée",
  campus: "Campus visé",
  education_level: "Niveau visé",
  grade: "Grade visé",
  section: "Section visée",
  class: "Classe visée",
};

const CIBLES_PERDUES: Record<TypePortee, string> = {
  school: "École",
  campus: "Campus supprimé ou non visible",
  education_level: "Niveau supprimé ou non visible",
  grade: "Grade supprimé ou non visible",
  section: "Section supprimée ou non visible",
  class: "Classe supprimée ou non visible",
};

function ciblesDeStructure(structure: Structure, type: TypePortee): Cible[] {
  if (type === "section") {
    return structure.sections.map(({ id, name, active }) => ({
      id,
      nom: name,
      actif: active,
    }));
  }
  if (type === "education_level") {
    return structure.levels.map(({ id, name }) => ({
      id,
      nom: name,
      actif: true,
    }));
  }
  return structure.levels.flatMap((niveau) =>
    niveau.cycles.flatMap((cycle) =>
      cycle.grades.map(({ id, name, active }) => ({
        id,
        nom: name,
        actif: active,
        precision: niveau.name,
      })),
    ),
  );
}

/** Campus, niveaux, grades ou sections ; `null` ne lit rien. */
function useEntites(type: TypePortee | null) {
  const { peut } = usePermissions();
  const deStructure =
    type === "education_level" || type === "grade" || type === "section";
  const structure = useLecture<Structure>(
    deStructure && peut("academic.class.read") ? "/academics/structure" : null,
    { fraicheur: FRAICHEUR_MS },
  );
  const campus = useLecture<{ items: Campus[] }>(
    type === "campus" && peut("tenant.settings.read")
      ? "/school/campuses"
      : null,
    { fraicheur: FRAICHEUR_MS },
  );
  const cibles = React.useMemo<Cible[]>(() => {
    if (type === "campus") {
      return (campus.data?.items ?? []).map(({ id, name, active }) => ({
        id,
        nom: name,
        actif: active,
      }));
    }
    return type && structure.data ? ciblesDeStructure(structure.data, type) : [];
  }, [type, structure.data, campus.data]);
  return { lecture: type === "campus" ? campus : structure, cibles };
}

/** Ce qu'on affiche d'une entité visée : son nom, ou pourquoi il manque. */
function useNomCible({ type, id }: PorteeRole): {
  nom: string | null;
  absence: string;
} {
  const { peut } = usePermissions();
  // Une classe d'une année passée n'est pas dans la liste : elle se lit seule.
  const classe = useLecture<Classe>(
    id && type === "class" && peut("academic.class.read")
      ? `/academics/classes/${id}`
      : null,
    { fraicheur: FRAICHEUR_MS },
  );
  const entites = useEntites(id && type !== "class" ? type : null);
  const lecture = type === "class" ? classe : entites.lecture;
  const nom =
    type === "class"
      ? classe.data?.display_name
      : entites.cibles.find((cible) => cible.id === id)?.nom;

  let absence = CIBLES_PERDUES[type];
  if (lecture.isLoading) absence = `${LIBELLES_TYPE_PORTEE[type]}…`;
  else if (lecture.error && ![403, 404].includes(lecture.error.statut)) {
    absence = `${LIBELLES_TYPE_PORTEE[type]} (nom indisponible)`;
  }
  return { nom: nom ?? null, absence };
}

function NomCible({ portee, suite }: { portee: PorteeRole; suite: boolean }) {
  const { type, id } = portee;
  const { nom, absence } = useNomCible(portee);
  const libelle = LIBELLES_TYPE_PORTEE[type];
  let texte = absence;
  if (id === null) texte = LIBELLES_TOUT_TYPE[type];
  else if (nom) {
    // Un campus s'appelle souvent « Campus Centre » : le mot ne se répète pas.
    texte = nom.toLowerCase().startsWith(libelle.toLowerCase())
      ? nom
      : `${libelle} ${nom}`;
  }
  return suite ? `, ${texte.charAt(0).toLowerCase()}${texte.slice(1)}` : texte;
}

/** Portée en toutes lettres : « Campus Centre, classe 1re Électronique A ». */
export function PorteeNommee({ scopes }: { scopes: PorteeRole[] }) {
  if (scopes.length === 0) return "Établissement";
  return trierPortees(scopes).map((portee, index) => (
    <NomCible
      key={clePortee(portee)}
      portee={portee}
      suite={index > 0}
    />
  ));
}

/** Cibles déjà choisies, chacune avec sa croix. */
export function PucesCibles({
  cibles,
  surRetrait,
}: {
  cibles: PorteeRole[];
  surRetrait: (cible: PorteeRole) => void;
}) {
  const id = React.useId();
  if (cibles.length === 0) return null;
  return (
    <ul aria-label="Cibles choisies" className="flex flex-wrap gap-2">
      {cibles.map((cible) => {
        const nom = `${id}-${clePortee(cible)}`;
        return (
          <li
            key={clePortee(cible)}
            className="inline-flex min-h-9 items-center gap-1 rounded-full bg-selection pl-3.5 text-small font-medium text-sur-selection"
          >
            <span id={nom} className="break-words">
              <PorteeNommee scopes={[cible]} />
            </span>
            <button
              type="button"
              id={`${nom}-retirer`}
              aria-label="Retirer"
              aria-labelledby={`${nom}-retirer ${nom}`}
              onClick={() => surRetrait(cible)}
              className="relative inline-flex size-9 shrink-0 items-center justify-center rounded-full after:absolute after:-inset-1 hover:bg-survol"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </li>
        );
      })}
    </ul>
  );
}

export type ChoixCibleProps = {
  type: TypePortee;
  /** `null` couvre tout le type. */
  valeur: string | null;
  surChangement: (id: string | null) => void;
  /** Texte du champ vide, quand il sert à ajouter une cible à d'autres. */
  invite?: string;
  /** Cibles déjà choisies : elles ne se proposent plus. */
  exclues?: PorteeRole[];
  id?: string;
  "aria-label"?: string;
  "aria-invalid"?: true;
  "aria-describedby"?: string;
  "aria-required"?: true;
};

/** Choisit par son nom l'entité visée ; sans choix, tout le type est couvert. */
export function ChoixCible({
  type,
  valeur,
  surChangement,
  invite = LIBELLES_TOUT_TYPE[type],
  exclues = [],
  ...champ
}: ChoixCibleProps) {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const classes = useLecture<{ items: Classe[] }>(
    type === "class" && annee && peut("academic.class.read")
      ? "/academics/classes"
      : null,
    { parametres: { year_id: annee?.id }, fraicheur: FRAICHEUR_MS },
  );
  const entites = useEntites(type === "class" ? null : type);
  const lecture = type === "class" ? classes : entites.lecture;
  const cibles =
    type === "class"
      ? (classes.data?.items ?? []).map<Cible>((classe) => ({
          id: classe.id,
          nom: classe.display_name,
          actif: classe.status !== "archived",
          precision: classe.campus?.name,
        }))
      : entites.cibles;
  const connue = cibles.find((cible) => cible.id === valeur);
  const { nom, absence } = useNomCible({ type, id: connue ? null : valeur });
  const choisie: Cible | null = valeur
    ? (connue ?? { id: valeur, nom: nom ?? absence, actif: true })
    : null;

  let aucun = "Aucun résultat.";
  if (lecture.isLoading) aucun = "Chargement…";
  else if (lecture.error) aucun = lecture.error.message;
  else if (!lecture.data) aucun = "Vous n'avez pas accès à cette liste.";

  return (
    <SelecteurRecherche<Cible>
      {...champ}
      options={cibles.filter(
        ({ id, actif }) =>
          actif && !exclues.some((autre) => autre.type === type && autre.id === id),
      )}
      cleDe={(cible) => cible.id}
      libelleDe={(cible) => cible.nom}
      detailDe={(cible) => cible.precision}
      valeur={choisie}
      surChangement={(cible) => surChangement(cible?.id ?? null)}
      invite={invite}
      aucun={aucun}
    />
  );
}
