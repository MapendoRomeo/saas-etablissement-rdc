/** Mise en grille d'une semaine de cours : fonctions pures, sans affichage. */

import type { Creneau, CoursPlanifie } from "./types";

export const JOURS = [
  { numero: 1, nom: "Lundi", court: "Lun" },
  { numero: 2, nom: "Mardi", court: "Mar" },
  { numero: 3, nom: "Mercredi", court: "Mer" },
  { numero: 4, nom: "Jeudi", court: "Jeu" },
  { numero: 5, nom: "Vendredi", court: "Ven" },
  { numero: 6, nom: "Samedi", court: "Sam" },
  { numero: 7, nom: "Dimanche", court: "Dim" },
] as const;

export function nomJour(numero: number): string {
  return JOURS[numero - 1]?.nom ?? "";
}

export type Plage = { debut: string; fin: string };

/** « 08:00 – 08:50 » */
export function formatPlage(debut: string, fin: string): string {
  return `${debut} – ${fin}`;
}

export function enMinutes(heure: string): number {
  const [heures = 0, minutes = 0] = heure.split(":").map(Number);
  return heures * 60 + minutes;
}

export function enHeure(minutes: number): string {
  const borne = Math.min(Math.max(Math.round(minutes), 0), 24 * 60 - 1);
  const deux = (n: number) => String(n).padStart(2, "0");
  return `${deux(Math.floor(borne / 60))}:${deux(borne % 60)}`;
}

export type LigneGrille =
  | {
      genre: "plage";
      cle: string;
      plage: Plage;
      /** Libellé commun aux jours (« 1re heure »), s'il ne varie pas. */
      libelle: string | null;
      /** Créneau de chaque jour affiché, dans l'ordre des colonnes. */
      creneaux: (Creneau | null)[];
    }
  /** Intervalle libre commun à tous les jours : récréation, pause. */
  | { genre: "pause"; cle: string; plage: Plage };

export type Grille = { jours: number[]; lignes: LigneGrille[] };

/**
 * Range les créneaux en lignes (une plage horaire) et colonnes (un jour). Des
 * jours aux horaires différents, ou deux niveaux, donnent simplement plus de
 * lignes ; seules les pauses communes à tous les jours sont montrées.
 */
export function construireGrille(creneaux: readonly Creneau[]): Grille {
  const jours = [...new Set(creneaux.map((c) => c.day_of_week))].sort(
    (a, b) => a - b,
  );
  const parPlage = new Map<string, Creneau[]>();
  for (const creneau of creneaux) {
    const cle = `${creneau.start_time}-${creneau.end_time}`;
    parPlage.set(cle, [...(parPlage.get(cle) ?? []), creneau]);
  }
  const plages = [...parPlage.entries()].sort(([a], [b]) => a.localeCompare(b));

  const lignes: LigneGrille[] = [];
  let finPrecedente: string | null = null;
  for (const [cle, membres] of plages) {
    const premier = membres[0]!;
    const plage = { debut: premier.start_time, fin: premier.end_time };
    if (finPrecedente !== null && plage.debut > finPrecedente) {
      lignes.push({
        genre: "pause",
        cle: `pause-${finPrecedente}`,
        plage: { debut: finPrecedente, fin: plage.debut },
      });
    }
    const libelles = new Set(membres.map((c) => c.label));
    lignes.push({
      genre: "plage",
      cle,
      plage,
      libelle: libelles.size === 1 ? premier.label : null,
      creneaux: jours.map(
        (jour) => membres.find((c) => c.day_of_week === jour) ?? null,
      ),
    });
    if (finPrecedente === null || plage.fin > finPrecedente) {
      finPrecedente = plage.fin;
    }
  }
  return { jours, lignes };
}

/** Cours de chaque créneau ; une salle ou un enseignant n'en a qu'un. */
export function coursParCreneau(
  cours: readonly CoursPlanifie[],
): ReadonlyMap<string, CoursPlanifie> {
  return new Map(cours.map((c) => [c.slot_id, c]));
}

export type PositionCase = { ligne: number; colonne: number };

/**
 * Case voisine au clavier : saute les pauses et les jours sans créneau à cette
 * heure ; reste sur place au bord de la grille.
 */
export function caseVoisine(
  grille: Grille,
  depuis: PositionCase,
  touche: string,
): PositionCase | null {
  const occupee = ({ ligne, colonne }: PositionCase) => {
    const rangee = grille.lignes[ligne];
    return rangee?.genre === "plage" && Boolean(rangee.creneaux[colonne]);
  };
  const avancer = (dl: number, dc: number): PositionCase | null => {
    let { ligne, colonne } = depuis;
    for (;;) {
      ligne += dl;
      colonne += dc;
      if (
        ligne < 0 ||
        colonne < 0 ||
        ligne >= grille.lignes.length ||
        colonne >= grille.jours.length
      ) {
        return null;
      }
      if (occupee({ ligne, colonne })) return { ligne, colonne };
    }
  };
  const extremite = (colonnes: number[]): PositionCase | null => {
    const colonne = colonnes.find((c) =>
      occupee({ ligne: depuis.ligne, colonne: c }),
    );
    return colonne === undefined ? null : { ligne: depuis.ligne, colonne };
  };
  const colonnes = grille.jours.map((_, index) => index);
  switch (touche) {
    case "ArrowDown":
      return avancer(1, 0);
    case "ArrowUp":
      return avancer(-1, 0);
    case "ArrowRight":
      return avancer(0, 1);
    case "ArrowLeft":
      return avancer(0, -1);
    case "Home":
      return extremite(colonnes);
    case "End":
      return extremite([...colonnes].reverse());
    default:
      return null;
  }
}

export type ModeleJournee = {
  /** Début de la première séance, « 07:30 ». */
  debut: string;
  seances: number;
  /** Durée d'une séance, en minutes. */
  duree: number;
  /** Rang de la séance suivie d'une pause ; 0 : pas de pause. */
  pauseApres: number;
  dureePause: number;
};

export type PlageNommee = {
  label: string;
  start_time: string;
  end_time: string;
};

/** Suite de séances d'une journée type : « 1re heure », « 2e heure »… */
export function composerJournee(modele: ModeleJournee): PlageNommee[] {
  let instant = enMinutes(modele.debut);
  return Array.from({ length: modele.seances }, (_, index) => {
    const debut = instant;
    instant += modele.duree;
    const plage = {
      label: `${index + 1}${index === 0 ? "re" : "e"} heure`,
      start_time: enHeure(debut),
      end_time: enHeure(instant),
    };
    if (index + 1 === modele.pauseApres) instant += modele.dureePause;
    return plage;
  });
}

/** Jour ISO en cours à Kinshasa (1 = lundi). */
export function jourActuel(date = new Date()): number {
  const nom = new Intl.DateTimeFormat("en-GB", {
    timeZone: "Africa/Kinshasa",
    weekday: "short",
  }).format(date);
  return ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].indexOf(nom) + 1;
}

/** Minutes écoulées depuis minuit à Kinshasa. */
export function minutesActuelles(date = new Date()): number {
  return enMinutes(
    new Intl.DateTimeFormat("en-GB", {
      timeZone: "Africa/Kinshasa",
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    }).format(date),
  );
}

/** Jour ISO et minutes depuis minuit, à Kinshasa. */
export type Instant = { jour: number; minutes: number };

/** Une plage est en cours de son début, compris, à sa fin, exclue. */
export function plageEnCours({ debut, fin }: Plage, minutes: number): boolean {
  return enMinutes(debut) <= minutes && minutes < enMinutes(fin);
}

export type CoursProche = {
  cours: CoursPlanifie;
  moment: "en-cours" | "aujourd-hui" | "plus-tard";
};

/** Cours qui se tient à cet instant, sinon le suivant de la semaine type. */
export function prochainCours(
  cours: readonly CoursPlanifie[],
  { jour, minutes }: Instant,
): CoursProche | null {
  const attente = (c: CoursPlanifie) => {
    const jours = (c.day_of_week - jour + 7) % 7;
    // Terminé aujourd'hui : il ne revient que la semaine suivante.
    return jours === 0 && enMinutes(c.end_time) <= minutes ? 7 : jours;
  };
  const premier = [...cours].sort(
    (a, b) =>
      attente(a) - attente(b) || a.start_time.localeCompare(b.start_time),
  )[0];
  if (!premier) return null;
  if (attente(premier) > 0) return { cours: premier, moment: "plus-tard" };
  return {
    cours: premier,
    moment:
      enMinutes(premier.start_time) <= minutes ? "en-cours" : "aujourd-hui",
  };
}

/** Écart entre volumes planifié et prévu, en heures ; `null` si non prévu. */
export function ecartHeures(
  planifie: string,
  prevu: string | null,
): number | null {
  return prevu === null ? null : Number(planifie) - Number(prevu);
}
