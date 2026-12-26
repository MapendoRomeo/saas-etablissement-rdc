/** Mise en grille d'une semaine et déplacement au clavier. */

import { describe, expect, it } from "vitest";
import {
  caseVoisine,
  composerJournee,
  construireGrille,
  ecartHeures,
  enHeure,
  jourActuel,
  minutesActuelles,
  prochainCours,
} from "@/features/timetable/semaine";
import type { CoursPlanifie, Creneau } from "@/features/timetable/types";

function creneau(
  jour: number,
  debut: string,
  fin: string,
  label = "Heure",
): Creneau {
  return {
    id: `${jour}-${debut}-${fin}`,
    education_level_id: null,
    day_of_week: jour,
    start_time: debut,
    end_time: fin,
    label,
    sequence: 1,
    active: true,
    version: 1,
  };
}

const SEMAINE = [
  creneau(2, "08:00", "08:50", "1re heure"),
  creneau(1, "08:00", "08:50", "1re heure"),
  creneau(1, "08:50", "09:40", "2e heure"),
  creneau(2, "08:50", "09:40", "Étude"),
  creneau(1, "10:00", "10:50", "3e heure"),
];

describe("grille d'une semaine", () => {
  it("range les plages en lignes, les jours en colonnes et montre la pause", () => {
    const grille = construireGrille(SEMAINE);
    expect(grille.jours).toEqual([1, 2]);
    expect(
      grille.lignes.map((l) => `${l.genre} ${l.plage.debut}-${l.plage.fin}`),
    ).toEqual([
      "plage 08:00-08:50",
      "plage 08:50-09:40",
      "pause 09:40-10:00",
      "plage 10:00-10:50",
    ]);
    const [premiere, deuxieme, , derniere] = grille.lignes;
    expect(premiere).toMatchObject({ libelle: "1re heure" });
    // Le libellé varie d'un jour à l'autre : il n'est pas mis en commun.
    expect(deuxieme).toMatchObject({ libelle: null });
    expect(
      derniere?.genre === "plage" && derniere.creneaux.map((c) => c?.id),
    ).toEqual(["1-10:00-10:50", undefined]);
  });

  it("n'annonce pas de pause entre des horaires qui se recouvrent", () => {
    const grille = construireGrille([
      creneau(1, "08:00", "09:30"),
      creneau(1, "08:30", "09:15"),
      creneau(2, "09:20", "10:00"),
    ]);
    expect(grille.lignes.every((l) => l.genre === "plage")).toBe(true);
  });

  it("déplace le focus en sautant les pauses et les cases sans créneau", () => {
    const grille = construireGrille(SEMAINE);
    const depuis = { ligne: 1, colonne: 0 };
    expect(caseVoisine(grille, depuis, "ArrowDown")).toEqual({
      ligne: 3,
      colonne: 0,
    });
    expect(caseVoisine(grille, depuis, "ArrowRight")).toEqual({
      ligne: 1,
      colonne: 1,
    });
    // Mardi n'a pas de troisième heure ; lundi est au bord gauche.
    expect(caseVoisine(grille, { ligne: 1, colonne: 1 }, "ArrowDown")).toBeNull();
    expect(caseVoisine(grille, depuis, "ArrowLeft")).toBeNull();
    expect(caseVoisine(grille, depuis, "End")).toEqual({ ligne: 1, colonne: 1 });
    expect(caseVoisine(grille, depuis, "a")).toBeNull();
  });

  it("suit le jour de Kinshasa, pas celui du temps universel", () => {
    // Mercredi, 23 h 30 à Kinshasa (UTC+1).
    expect(jourActuel(new Date("2026-12-23T22:30:00Z"))).toBe(3);
    // Mercredi, 23 h 30 universelles : déjà jeudi à Kinshasa.
    expect(jourActuel(new Date("2026-12-23T23:30:00Z"))).toBe(4);
    expect(jourActuel(new Date("2026-12-27T12:00:00Z"))).toBe(7);
  });
});

describe("journée type", () => {
  it("enchaîne les séances et place la récréation après la séance voulue", () => {
    expect(
      composerJournee({
        debut: "07:30",
        seances: 4,
        duree: 50,
        pauseApres: 2,
        dureePause: 20,
      }).map((p) => `${p.label} ${p.start_time}-${p.end_time}`),
    ).toEqual([
      "1re heure 07:30-08:20",
      "2e heure 08:20-09:10",
      "3e heure 09:30-10:20",
      "4e heure 10:20-11:10",
    ]);
  });

  it("borne les heures à la journée et compare les volumes", () => {
    expect(enHeure(24 * 60 + 30)).toBe("23:59");
    expect(ecartHeures("3", "4.0")).toBe(-1);
    expect(ecartHeures("3", null)).toBeNull();
  });
});

describe("cours du moment", () => {
  const cours = (jour: number, debut: string, fin: string): CoursPlanifie => ({
    id: `${jour}-${debut}`,
    slot_id: `${jour}-${debut}-${fin}`,
    slot_label: "Heure",
    day_of_week: jour,
    start_time: debut,
    end_time: fin,
    class_subject_id: "cs",
    subject: { id: "m", name: "Mathématiques" },
    class: { id: "c", display_name: "1re Électronique A" },
    teacher: { id: "t", display_name: "Kalala Grâce" },
    room: null,
  });
  const semaine = [
    cours(3, "08:00", "08:50"),
    cours(1, "10:00", "10:50"),
    cours(1, "08:00", "08:50"),
  ];
  const a = (jour: number, minutes: number) => {
    const proche = prochainCours(semaine, { jour, minutes });
    return proche && `${proche.moment} ${proche.cours.id}`;
  };

  it("suit la journée, puis la semaine, et recommence le lundi", () => {
    expect(a(1, 7 * 60)).toBe("aujourd-hui 1-08:00");
    expect(a(1, 8 * 60)).toBe("en-cours 1-08:00");
    // À 08:50 le cours est fini : le suivant prend sa place.
    expect(a(1, 8 * 60 + 50)).toBe("aujourd-hui 1-10:00");
    expect(a(1, 11 * 60)).toBe("plus-tard 3-08:00");
    expect(a(3, 9 * 60)).toBe("plus-tard 1-08:00");
    expect(a(7, 0)).toBe("plus-tard 1-08:00");
  });

  it("ne promet rien sans cours", () => {
    expect(prochainCours([], { jour: 1, minutes: 0 })).toBeNull();
  });

  it("lit l'heure de Kinshasa, pas celle du poste", () => {
    expect(minutesActuelles(new Date("2026-12-24T23:30:00Z"))).toBe(30);
  });
});
