"use client";

/**
 * Enregistrement continu de notes, sans perte : une évaluation, ou toutes celles
 * d'un carnet.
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
  /** Un élève dans une évaluation. */
  id: string;
  /** Texte de la cellule ; « Abs » pour un élève absent. */
  texte: string;
  commentaire: string;
  etat: EtatLigne;
  erreur?: string;
  /** Valeur du serveur en conflit avec la saisie. */
  serveur?: NoteServeur;
  /** Seuls les commentaires diffèrent : la note, elle, n'est pas en cause. */
  conflitDeCommentaire: boolean;
};

type NoteLue = {
  score: string | null;
  is_absent: boolean;
  comment: string | null;
  version: number | null;
};

/** Ce qu'il faut d'une évaluation pour y saisir des notes. */
export type FeuilleSaisie = {
  evaluation: { id: string; max_score: string };
  editable: boolean;
  marks: readonly (NoteLue & { enrollment_id: string })[];
};

type Reference = {
  score: string | null;
  absent: boolean;
  commentaire: string;
  version: number | null;
};

const cleCellule = (evaluation: string, eleve: string) =>
  `${evaluation}/${eleve}`;

/** Texte d'une cellule pour un élève absent. */
export const ABSENT = "Abs";

function texteDe(score: string | null, absent: boolean): string {
  return absent ? ABSENT : enChamp(score);
}

function referenceDe(note: NoteLue | null): Reference {
  return {
    score: note?.score ?? null,
    absent: note?.is_absent ?? false,
    commentaire: note?.comment ?? "",
    version: note?.version ?? null,
  };
}

type Modele = {
  maxima: Record<string, number>;
  references: Record<string, Reference>;
  textes: Record<string, string>;
  commentaires: Record<string, string>;
  etats: Record<string, EtatLigne>;
  erreurs: Record<string, string | undefined>;
  conflits: Record<string, NoteServeur | undefined>;
};

const cleBrouillon = (tenant: string, evaluation: string) =>
  `saas.notes.${tenant}.${evaluation}`;
const cleCommentaires = (tenant: string, evaluation: string) =>
  `${cleBrouillon(tenant, evaluation)}.commentaires`;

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
  feuilles: readonly FeuilleSaisie[],
  tenant: string,
): Modele {
  const modele: Modele = {
    maxima: {},
    references: {},
    textes: {},
    commentaires: {},
    etats: {},
    erreurs: {},
    conflits: {},
  };
  for (const { evaluation, editable, marks } of feuilles) {
    const lire = (cle: string) => (editable ? lireBrouillon(cle) : {});
    const textes = lire(cleBrouillon(tenant, evaluation.id));
    const commentaires = lire(cleCommentaires(tenant, evaluation.id));
    for (const note of marks) {
      const id = cleCellule(evaluation.id, note.enrollment_id);
      const reference = referenceDe(note);
      modele.maxima[id] = Number(evaluation.max_score);
      modele.references[id] = reference;
      modele.textes[id] =
        textes[note.enrollment_id] ?? texteDe(note.score, note.is_absent);
      modele.commentaires[id] =
        commentaires[note.enrollment_id] ?? reference.commentaire;
      Object.assign(modele, evaluer(modele, id));
    }
  }
  return modele;
}

/** La note tapée est-elle celle de `reference` ? Une saisie illisible, jamais. */
function memeNote(modele: Modele, id: string, reference: Reference): boolean {
  const saisie = lireSaisie(modele.textes[id] ?? "", modele.maxima[id]!);
  if (saisie.type === "invalide") return false;
  const score = saisie.type === "note" ? saisie.valeur : null;
  return (
    (saisie.type === "absent") === reference.absent &&
    memeDecimal(score, reference.score)
  );
}

const memeCommentaire = (modele: Modele, id: string, reference: Reference) =>
  (modele.commentaires[id] ?? "").trim() === reference.commentaire;

/** Recalcule l'état d'une ligne après un changement de texte ou de référence. */
function evaluer(modele: Modele, id: string): Modele {
  const reference = modele.references[id]!;
  const saisie = lireSaisie(modele.textes[id] ?? "", modele.maxima[id]!);
  let etat: EtatLigne;
  let erreur: string | undefined;
  if (saisie.type === "invalide") {
    etat = "invalide";
    erreur = saisie.message;
  } else {
    const inchangee =
      memeNote(modele, id, reference) && memeCommentaire(modele, id, reference);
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

/**
 * Reprend la valeur du serveur en gardant ce qui a été changé ici, et seulement
 * cela : corriger une note n'efface pas le commentaire ajouté par un collègue.
 */
function fusionner(modele: Modele, id: string, serveur: Reference): Modele {
  const avant = modele.references[id]!;
  return evaluer(
    {
      ...modele,
      references: { ...modele.references, [id]: serveur },
      conflits: { ...modele.conflits, [id]: undefined },
      textes: memeNote(modele, id, avant)
        ? { ...modele.textes, [id]: texteDe(serveur.score, serveur.absent) }
        : modele.textes,
      commentaires: memeCommentaire(modele, id, avant)
        ? { ...modele.commentaires, [id]: serveur.commentaire }
        : modele.commentaires,
    },
    id,
  );
}

/** Ce que deux personnes ont changé en même temps, chacune à sa façon. */
function enConflit(
  modele: Modele,
  id: string,
  serveur: Reference,
): "note" | "commentaire" | null {
  const avant = modele.references[id]!;
  const noteChangee =
    avant.absent !== serveur.absent || !memeDecimal(avant.score, serveur.score);
  if (
    noteChangee &&
    !memeNote(modele, id, avant) &&
    !memeNote(modele, id, serveur)
  ) {
    return "note";
  }
  return avant.commentaire !== serveur.commentaire &&
    !memeCommentaire(modele, id, avant) &&
    !memeCommentaire(modele, id, serveur)
    ? "commentaire"
    : null;
}

type Action =
  | { type: "saisir"; id: string; texte: string }
  | { type: "commenter"; id: string; texte: string }
  | { type: "envoyer"; ids: string[] }
  | { type: "reponse"; grille: GrilleApi }
  | { type: "echec"; ids: string[] }
  /** Revient à la valeur enregistrée. */
  | { type: "annuler"; id: string }
  /** Réécrit « 9.75 » ou « 12,50 » comme les autres notes. */
  | { type: "mettre-en-forme"; id: string }
  | { type: "garder-serveur"; id: string }
  | { type: "imposer"; id: string };

function reduire(modele: Modele, action: Action): Modele {
  switch (action.type) {
    case "saisir": {
      if (modele.etats[action.id] === "conflit") return modele;
      return evaluer(
        { ...modele, textes: { ...modele.textes, [action.id]: action.texte } },
        action.id,
      );
    }
    case "commenter": {
      if (modele.etats[action.id] === "conflit") return modele;
      return evaluer(
        {
          ...modele,
          commentaires: { ...modele.commentaires, [action.id]: action.texte },
        },
        action.id,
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
        const id = cleCellule(
          action.grille.evaluation.id,
          resultat.enrollment_id,
        );
        if (!suivant.references[id]) continue;
        const serveur = referenceDe(resultat.mark);
        if (resultat.status !== "conflict" || !resultat.mark) {
          // Frappe continuée pendant l'envoi : elle repart au tour suivant.
          suivant = evaluer(
            {
              ...suivant,
              references: { ...suivant.references, [id]: serveur },
            },
            id,
          );
        } else if (enConflit(suivant, id, serveur) === null) {
          // Chacun a changé autre chose : rien à choisir, la ligne repart.
          suivant = fusionner(suivant, id, serveur);
        } else {
          suivant = {
            ...suivant,
            etats: { ...suivant.etats, [id]: "conflit" },
            conflits: { ...suivant.conflits, [id]: resultat.mark },
          };
        }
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
      );
    }
    case "mettre-en-forme": {
      const avant = modele.textes[action.id] ?? "";
      const lue = lireSaisie(avant, modele.maxima[action.id] ?? 0);
      if (lue.type !== "note") return modele;
      const texte = enChamp(lue.valeur);
      return texte === avant
        ? modele
        : { ...modele, textes: { ...modele.textes, [action.id]: texte } };
    }
    case "imposer": {
      const serveur = modele.conflits[action.id];
      return serveur
        ? fusionner(modele, action.id, referenceDe(serveur))
        : modele;
    }
    case "garder-serveur": {
      const serveur = modele.conflits[action.id];
      if (!serveur) return modele;
      const reference = referenceDe(serveur);
      return evaluer(
        {
          ...modele,
          references: { ...modele.references, [action.id]: reference },
          conflits: { ...modele.conflits, [action.id]: undefined },
          textes: {
            ...modele.textes,
            [action.id]: texteDe(reference.score, reference.absent),
          },
          commentaires: {
            ...modele.commentaires,
            [action.id]: reference.commentaire,
          },
        },
        action.id,
      );
    }
  }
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

/** Saisie de plusieurs évaluations à la fois, chacune enregistrée par sa route. */
export function useSaisies(feuilles: readonly FeuilleSaisie[]) {
  const session = useSession();
  const client = useQueryClient();
  const tenant = session.tenant.id;
  const editable = feuilles.some((feuille) => feuille.editable);
  const [modele, agir] = React.useReducer(reduire, null, () =>
    modeleInitial(feuilles, tenant),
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
    const depart = courant.current;
    const { etats, textes, commentaires, references, maxima } = depart;
    const ids = Object.keys(etats).filter(
      (id) => etats[id] === "modifiee" || etats[id] === "echec",
    );
    if (ids.length === 0) return true;
    const parEvaluation = new Map<string, LigneEnvoi[]>();
    for (const id of ids) {
      const [evaluation = "", eleve = ""] = id.split("/");
      const saisie = lireSaisie(textes[id] ?? "", maxima[id]!);
      const lignes = parEvaluation.get(evaluation) ?? [];
      lignes.push({
        enrollment_id: eleve,
        score: saisie.type === "note" ? saisie.valeur : null,
        is_absent: saisie.type === "absent",
        ...(memeCommentaire(depart, id, references[id]!)
          ? {}
          : { comment: (commentaires[id] ?? "").trim() || null }),
        version: references[id]?.version ?? undefined,
      });
      parEvaluation.set(evaluation, lignes);
    }
    enCours.current = true;
    agir({ type: "envoyer", ids });
    let echec: EchecApi | null = null;
    let recues = false;
    for (const [evaluation, lignes] of parEvaluation) {
      const chemin = `/assessment/evaluations/${evaluation}/marks`;
      const lot = await transmettre(chemin, lignes);
      for (const grille of lot.acceptees) agir({ type: "reponse", grille });
      const derniere = lot.acceptees.at(-1);
      // Les compteurs suivent sans relire la grille ; la liste, à son retour.
      if (derniere) client.setQueryData(cleLecture(chemin), derniere);
      recues ||= derniere !== undefined;
      echec = lot.echec ?? echec;
    }
    enCours.current = false;
    if (recues) {
      setEnregistreA(new Date());
      void client.invalidateQueries({
        predicate: ({ queryKey }) =>
          queryKey[1] === "/assessment/evaluations" ||
          String(queryKey[1]).endsWith("/gradebook"),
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
  }, [client]);

  const aEnvoyer = Object.values(modele.etats).filter(
    (etat) => etat === "modifiee",
  ).length;
  const enEchec = Object.values(modele.etats).some((etat) => etat === "echec");

  // Le texte entre dans les dépendances : chaque frappe repousse l'envoi.
  React.useEffect(() => {
    if (!editable || aEnvoyer === 0) return;
    const minuterie = window.setTimeout(
      () => void envoyer(),
      DELAI_ENREGISTREMENT_MS,
    );
    return () => window.clearTimeout(minuterie);
  }, [aEnvoyer, envoyer, editable, modele]);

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

  // Une feuille relue avec les mêmes évaluations garde ses brouillons.
  const modifiables = feuilles
    .filter((feuille) => feuille.editable)
    .map((feuille) => feuille.evaluation.id)
    .join(" ");
  React.useEffect(() => {
    for (const evaluation of modifiables.split(" ").filter(Boolean)) {
      const prefixe = cleCellule(evaluation, "");
      const garder = (
        valeurs: Record<string, string>,
        inchange: typeof memeNote,
      ) =>
        Object.fromEntries(
          Object.entries(valeurs)
            .filter(
              ([id]) =>
                id.startsWith(prefixe) &&
                EN_ATTENTE.includes(modele.etats[id]!) &&
                !inchange(modele, id, modele.references[id]!),
            )
            .map(([id, valeur]) => [id.slice(prefixe.length), valeur]),
        );
      ecrireBrouillon(
        cleBrouillon(tenant, evaluation),
        garder(modele.textes, memeNote),
      );
      ecrireBrouillon(
        cleCommentaires(tenant, evaluation),
        garder(modele.commentaires, memeCommentaire),
      );
    }
  }, [modele, modifiables, tenant]);

  const lignes: Record<string, LigneSaisie> = Object.fromEntries(
    Object.keys(modele.textes).map((id) => {
      const serveur = modele.conflits[id];
      return [
        id,
        {
          id,
          texte: modele.textes[id] ?? "",
          commentaire: modele.commentaires[id] ?? "",
          etat: modele.etats[id] ?? "manquante",
          erreur: modele.erreurs[id],
          serveur,
          conflitDeCommentaire:
            serveur !== undefined &&
            enConflit(modele, id, referenceDe(serveur)) === "commentaire",
        },
      ];
    }),
  );
  const compter = (etat: EtatLigne) =>
    Object.values(modele.etats).filter((valeur) => valeur === etat).length;

  return {
    /** Cellule d'un élève dans une évaluation. */
    ligne: (evaluation: string, eleve: string): LigneSaisie | undefined =>
      lignes[cleCellule(evaluation, eleve)],
    saisir: (id: string, texte: string) => agir({ type: "saisir", id, texte }),
    commenter: (id: string, texte: string) =>
      agir({ type: "commenter", id, texte }),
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

/** Saisie d'une seule évaluation : `lignes` y est rangé par élève. */
export function useSaisieNotes(grille: GrilleApi) {
  const saisies = useSaisies([grille]);
  const lignes: Record<string, LigneSaisie | undefined> = Object.fromEntries(
    grille.marks.map((note) => [
      note.enrollment_id,
      saisies.ligne(grille.evaluation.id, note.enrollment_id),
    ]),
  );
  return { ...saisies, lignes };
}

export type Saisies = ReturnType<typeof useSaisies>;
export type SaisieNotes = ReturnType<typeof useSaisieNotes>;
