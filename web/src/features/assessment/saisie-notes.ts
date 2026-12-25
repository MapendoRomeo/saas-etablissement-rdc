"use client";

/**
 * Enregistrement continu d'une grille de notes, sans perte.
 *
 * Chaque ligne modifiée part d'elle-même peu après la frappe. Tant qu'elle
 * n'est pas confirmée par l'API, elle reste à l'écran, marquée comme non
 * enregistrée, et gardée dans ce navigateur : une coupure de réseau ou un onglet
 * fermé ne perd pas la saisie. Une ligne changée entre-temps par quelqu'un
 * d'autre n'écrase rien : les deux valeurs sont proposées.
 */

import * as React from "react";
import { appelApi, type EchecApi } from "@/lib/api/client";
import { cleLecture } from "@/lib/api/requetes";
import { useSession } from "@/lib/session";
import {
  enChamp,
  lireSaisie,
  memeDecimal,
} from "@/features/assessment/outils";
import type {
  GrilleApi,
  LigneEnvoi,
  NoteEleve,
  NoteServeur,
} from "@/features/assessment/types";
import { useQueryClient } from "@tanstack/react-query";

/** Attente après la dernière frappe avant d'enregistrer. */
export const DELAI_ENREGISTREMENT_MS = 900;
const DELAI_NOUVEL_ESSAI_MS = 8_000;

export type EtatLigne =
  | "manquante"
  | "enregistree"
  | "modifiee"
  | "envoi"
  | "invalide"
  | "conflit"
  | "echec";

export type LigneSaisie = {
  id: string;
  /** Texte de la cellule ; « Abs » pour un élève absent. */
  texte: string;
  etat: EtatLigne;
  erreur?: string;
  /** Valeur du serveur en conflit avec la saisie. */
  serveur?: NoteServeur;
};

type Reference = {
  score: string | null;
  absent: boolean;
  version: number | null;
};

/** Texte d'une cellule pour un élève absent. */
export const ABSENT = "Abs";

function texteDe(score: string | null, absent: boolean): string {
  return absent ? ABSENT : enChamp(score);
}

function referenceDe(note: {
  score: string | null;
  is_absent: boolean;
  version: number | null;
}): Reference {
  return { score: note.score, absent: note.is_absent, version: note.version };
}

type Modele = {
  references: Record<string, Reference>;
  textes: Record<string, string>;
  etats: Record<string, EtatLigne>;
  erreurs: Record<string, string | undefined>;
  conflits: Record<string, NoteServeur | undefined>;
};

const cleBrouillon = (tenant: string, evaluation: string) =>
  `saas.notes.${tenant}.${evaluation}`;

function lireBrouillon(cle: string): Record<string, string> {
  try {
    const lu: unknown = JSON.parse(window.localStorage.getItem(cle) ?? "{}");
    if (typeof lu !== "object" || lu === null) return {};
    return Object.fromEntries(
      Object.entries(lu).filter(
        (paire): paire is [string, string] => typeof paire[1] === "string",
      ),
    );
  } catch {
    return {};
  }
}

function ecrireBrouillon(cle: string, textes: Record<string, string>): void {
  try {
    if (Object.keys(textes).length === 0) window.localStorage.removeItem(cle);
    else window.localStorage.setItem(cle, JSON.stringify(textes));
  } catch {
    // Stockage indisponible : l'avertissement de sortie reste la protection.
  }
}

function modeleInitial(
  notes: readonly NoteEleve[],
  maximum: number,
  brouillon: Record<string, string>,
): Modele {
  const modele: Modele = {
    references: {},
    textes: {},
    etats: {},
    erreurs: {},
    conflits: {},
  };
  for (const note of notes) {
    const id = note.enrollment_id;
    const reference = referenceDe(note);
    modele.references[id] = reference;
    modele.textes[id] = brouillon[id] ?? texteDe(note.score, note.is_absent);
    Object.assign(modele, evaluer(modele, id, maximum));
  }
  return modele;
}

/** Recalcule l'état d'une ligne après un changement de texte ou de référence. */
function evaluer(modele: Modele, id: string, maximum: number): Modele {
  const texte = modele.textes[id] ?? "";
  const reference = modele.references[id]!;
  const saisie = lireSaisie(texte, maximum);
  let etat: EtatLigne;
  let erreur: string | undefined;
  if (saisie.type === "invalide") {
    etat = "invalide";
    erreur = saisie.message;
  } else {
    const score = saisie.type === "note" ? saisie.valeur : null;
    const absent = saisie.type === "absent";
    const inchangee =
      absent === reference.absent && memeDecimal(score, reference.score);
    etat = !inchangee
      ? "modifiee"
      : saisie.type === "vide"
        ? "manquante"
        : "enregistree";
  }
  return {
    ...modele,
    etats: { ...modele.etats, [id]: etat },
    erreurs: { ...modele.erreurs, [id]: erreur },
  };
}

type Action =
  | { type: "saisir"; id: string; texte: string }
  | { type: "envoyer"; ids: string[] }
  | { type: "reponse"; grille: GrilleApi }
  | { type: "echec"; ids: string[] }
  /** Revient à la valeur enregistrée. */
  | { type: "annuler"; id: string }
  /** Réécrit « 9.75 » ou « 12,50 » comme les autres notes. */
  | { type: "mettre-en-forme"; id: string }
  | { type: "garder-serveur"; id: string }
  | { type: "imposer"; id: string };

function reduire(maximum: number) {
  return (modele: Modele, action: Action): Modele => {
    switch (action.type) {
      case "saisir": {
        if (modele.etats[action.id] === "conflit") return modele;
        return evaluer(
          {
            ...modele,
            textes: { ...modele.textes, [action.id]: action.texte },
          },
          action.id,
          maximum,
        );
      }
      case "envoyer":
        return {
          ...modele,
          etats: {
            ...modele.etats,
            ...Object.fromEntries(action.ids.map((id) => [id, "envoi" as const])),
          },
        };
      case "reponse": {
        let suivant = modele;
        for (const resultat of action.grille.results ?? []) {
          const id = resultat.enrollment_id;
          if (!suivant.references[id]) continue;
          if (resultat.status === "conflict" && resultat.mark) {
            suivant = {
              ...suivant,
              etats: { ...suivant.etats, [id]: "conflit" },
              conflits: { ...suivant.conflits, [id]: resultat.mark },
            };
            continue;
          }
          const reference = resultat.mark
            ? referenceDe(resultat.mark)
            : { score: null, absent: false, version: null };
          suivant = {
            ...suivant,
            references: { ...suivant.references, [id]: reference },
          };
          // Frappe continuée pendant l'envoi : elle repart au tour suivant.
          suivant = evaluer(suivant, id, maximum);
        }
        return suivant;
      }
      case "echec":
        return {
          ...modele,
          etats: {
            ...modele.etats,
            ...Object.fromEntries(
              action.ids
                .filter((id) => modele.etats[id] === "envoi")
                .map((id) => [id, "echec" as const]),
            ),
          },
        };
      case "annuler": {
        const reference = modele.references[action.id];
        if (!reference || modele.etats[action.id] === "conflit") return modele;
        const texte = texteDe(reference.score, reference.absent);
        return evaluer(
          { ...modele, textes: { ...modele.textes, [action.id]: texte } },
          action.id,
          maximum,
        );
      }
      case "mettre-en-forme": {
        const avant = modele.textes[action.id] ?? "";
        const lue = lireSaisie(avant, maximum);
        if (lue.type !== "note") return modele;
        const texte = enChamp(lue.valeur);
        return texte === avant
          ? modele
          : {
              ...modele,
              textes: { ...modele.textes, [action.id]: texte },
            };
      }
      case "garder-serveur":
      case "imposer": {
        const serveur = modele.conflits[action.id];
        if (!serveur) return modele;
        const base: Modele = {
          ...modele,
          references: {
            ...modele.references,
            [action.id]: referenceDe(serveur),
          },
          conflits: { ...modele.conflits, [action.id]: undefined },
          textes:
            action.type === "garder-serveur"
              ? {
                  ...modele.textes,
                  [action.id]: texteDe(serveur.score, serveur.is_absent),
                }
              : modele.textes,
        };
        return evaluer(base, action.id, maximum);
      }
    }
  };
}

const EN_ATTENTE: readonly EtatLigne[] = [
  "modifiee",
  "envoi",
  "echec",
  "conflit",
  "invalide",
];

/** Refus dû au contenu d'une ligne (élève parti, valeur), pas à l'évaluation. */
const REFUS_D_UNE_LIGNE = ["NOT_FOUND", "MARK_OUT_OF_RANGE", "VALIDATION_ERROR"];

/**
 * Envoie un lot. Si une ligne le fait refuser, chacune repart seule : elle ne
 * doit pas retenir les notes des autres élèves.
 */
async function transmettre(
  chemin: string,
  lignes: LigneEnvoi[],
): Promise<{ acceptees: GrilleApi[]; echec: EchecApi | null }> {
  const envoyer = (marks: LigneEnvoi[]) =>
    appelApi<GrilleApi>("PUT", chemin, { corps: { marks } });
  const lot = await envoyer(lignes);
  if (lot.ok) return { acceptees: [lot.donnees], echec: null };
  if (lignes.length === 1 || !REFUS_D_UNE_LIGNE.includes(lot.code)) {
    return { acceptees: [], echec: lot };
  }
  const acceptees: GrilleApi[] = [];
  let echec: EchecApi | null = null;
  for (const ligne of lignes) {
    const seule = await envoyer([ligne]);
    if (seule.ok) acceptees.push(seule.donnees);
    else echec = seule;
  }
  return { acceptees, echec };
}

export type ErreurEnregistrement = {
  message: string;
  requestId?: string;
  /** L'API a refusé la saisie : réessayer n'y changera rien. */
  definitive: boolean;
};

export function useSaisieNotes(grille: GrilleApi) {
  const session = useSession();
  const client = useQueryClient();
  const evaluation = grille.evaluation;
  const maximum = Number(evaluation.max_score);
  const cle = cleBrouillon(session.tenant.id, evaluation.id);
  const reducteur = React.useMemo(() => reduire(maximum), [maximum]);
  const [modele, agir] = React.useReducer(reducteur, null, () =>
    modeleInitial(
      grille.marks,
      maximum,
      grille.editable ? lireBrouillon(cle) : {},
    ),
  );
  const [restaurees] = React.useState(
    () =>
      Object.values(modele.etats).filter((etat) => etat === "modifiee").length,
  );
  const [enregistreA, setEnregistreA] = React.useState<Date | null>(null);
  const [erreur, setErreur] = React.useState<ErreurEnregistrement | null>(null);
  const enCours = React.useRef(false);
  const courant = React.useRef(modele);
  React.useEffect(() => {
    courant.current = modele;
  }, [modele]);

  const envoyer = React.useCallback(async (): Promise<boolean> => {
    if (enCours.current) return false;
    const { etats, textes, references } = courant.current;
    const ids = Object.keys(etats).filter(
      (id) => etats[id] === "modifiee" || etats[id] === "echec",
    );
    if (ids.length === 0) return true;
    const lignes = ids.map((id): LigneEnvoi => {
      const saisie = lireSaisie(textes[id] ?? "", maximum);
      return {
        enrollment_id: id,
        score: saisie.type === "note" ? saisie.valeur : null,
        is_absent: saisie.type === "absent",
        version: references[id]?.version ?? undefined,
      };
    });
    enCours.current = true;
    agir({ type: "envoyer", ids });
    const chemin = `/assessment/evaluations/${evaluation.id}/marks`;
    const { acceptees, echec } = await transmettre(chemin, lignes);
    enCours.current = false;
    for (const grille of acceptees) agir({ type: "reponse", grille });
    const derniere = acceptees.at(-1);
    if (derniere) {
      setEnregistreA(new Date());
      // Les compteurs suivent sans relire la grille ; la liste, à son retour.
      client.setQueryData(cleLecture(chemin), derniere);
      void client.invalidateQueries({
        predicate: ({ queryKey }) => queryKey[1] === "/assessment/evaluations",
      });
    }
    if (echec) agir({ type: "echec", ids });
    setErreur(
      echec && {
        message:
          echec.statut === 0
            ? "Connexion interrompue. Votre saisie est gardée sur cet appareil et sera renvoyée dès le retour du réseau."
            : echec.message,
        requestId: echec.requestId,
        definitive: echec.statut >= 400 && echec.statut < 500,
      },
    );
    return echec === null;
  }, [client, evaluation.id, maximum]);

  const aEnvoyer = Object.values(modele.etats).filter(
    (etat) => etat === "modifiee",
  ).length;
  const enEchec = Object.values(modele.etats).some((etat) => etat === "echec");

  // Le texte entre dans les dépendances : chaque frappe repousse l'envoi.
  React.useEffect(() => {
    if (!grille.editable || aEnvoyer === 0) return;
    const minuterie = window.setTimeout(
      () => void envoyer(),
      DELAI_ENREGISTREMENT_MS,
    );
    return () => window.clearTimeout(minuterie);
  }, [aEnvoyer, envoyer, grille.editable, modele]);

  React.useEffect(() => {
    if (!enEchec || erreur?.definitive) return;
    const reprendre = () => void envoyer();
    const minuterie = window.setInterval(reprendre, DELAI_NOUVEL_ESSAI_MS);
    window.addEventListener("online", reprendre);
    return () => {
      window.clearInterval(minuterie);
      window.removeEventListener("online", reprendre);
    };
  }, [enEchec, envoyer, erreur?.definitive]);

  React.useEffect(() => {
    if (!grille.editable) return;
    const nonConfirmees = Object.fromEntries(
      Object.entries(modele.textes).filter(([id]) =>
        EN_ATTENTE.includes(modele.etats[id]!),
      ),
    );
    ecrireBrouillon(cle, nonConfirmees);
  }, [cle, grille.editable, modele.etats, modele.textes]);

  const lignes: Record<string, LigneSaisie> = Object.fromEntries(
    Object.keys(modele.textes).map((id) => [
      id,
      {
        id,
        texte: modele.textes[id] ?? "",
        etat: modele.etats[id] ?? "manquante",
        erreur: modele.erreurs[id],
        serveur: modele.conflits[id],
      },
    ]),
  );
  const compter = (etat: EtatLigne) =>
    Object.values(modele.etats).filter((valeur) => valeur === etat).length;

  return {
    lignes,
    saisir: (id: string, texte: string) => agir({ type: "saisir", id, texte }),
    annuler: (id: string) => agir({ type: "annuler", id }),
    mettreEnForme: (id: string) => agir({ type: "mettre-en-forme", id }),
    garderServeur: (id: string) => agir({ type: "garder-serveur", id }),
    imposer: (id: string) => agir({ type: "imposer", id }),
    enregistrer: envoyer,
    enregistreA,
    erreur,
    restaurees,
    conflits: compter("conflit"),
    invalides: compter("invalide"),
    enEnvoi: compter("envoi") > 0,
    /** Au moins une ligne partira d'elle-même ; une note à corriger, non. */
    enAttente: compter("modifiee") + compter("envoi") + compter("echec") > 0,
    /** Au moins une ligne n'est pas confirmée par l'API. */
    nonEnregistre: Object.values(modele.etats).some((etat) =>
      EN_ATTENTE.includes(etat),
    ),
  };
}

export type SaisieNotes = ReturnType<typeof useSaisieNotes>;
