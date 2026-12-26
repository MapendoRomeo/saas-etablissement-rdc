"use client";

/** Assiduité d'une classe et d'un élève (US-10-03, UX-ATT-06). */

import * as React from "react";
import { Avancement } from "@/components/patterns/avancement";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { DateField } from "@/components/patterns/date-field";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { Initiales } from "@/components/patterns/initiales";
import { MenuFiltre, TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  ETATS_FEUILLE,
  STATUTS,
  decrireStatut,
  nommerAbsences,
  nommerSeance,
  plage,
  pluriel,
  resumer,
  taux,
} from "@/features/attendance/libelles";
import { lienFeuille } from "@/features/attendance/liens";
import { useParametresUrl } from "@/features/attendance/parametres-url";
import type {
  AssiduiteClasse,
  Bilan,
  FeuillePassee,
  HistoriqueEleve,
  RefClasse,
} from "@/features/attendance/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { useAnnee } from "@/lib/session";

const DEFINITION =
  "Taux d'assiduité : présents et retards, rapportés aux appels validés. Une absence justifiée reste une absence.";

const lienEleve = (id: string) => `/scolarite/presences/eleves/${id}`;

/**
 * Période lue dans l'URL. À l'envers, elle ne part pas à l'API : son refus
 * remplacerait l'écran, champs compris, dès l'année tapée au clavier.
 */
function usePeriode() {
  const { lire } = useParametresUrl();
  const from = lire("from");
  const to = lire("to");
  const erreur =
    from && to && to < from ? "La fin ne peut pas précéder le début." : undefined;
  return { bornes: erreur ? {} : { from, to }, erreur };
}

/** Bornes facultatives d'une période, portées par l'URL. */
function ChampsPeriode() {
  const { lire, modifier } = useParametresUrl();
  const { erreur } = usePeriode();
  const bornes = [
    { cle: "from", libelle: "Du" },
    { cle: "to", libelle: "Au" },
  ];
  return (
    <>
      {bornes.map(({ cle, libelle }) => (
        <FormField
          key={cle}
          id={`periode-${cle}`}
          label={libelle}
          error={cle === "to" ? erreur : undefined}
          className="w-40"
        >
          <DateField
            value={lire(cle)}
            onChange={(evenement) =>
              modifier({ [cle]: evenement.target.value, page: null })
            }
          />
        </FormField>
      ))}
      {lire("from") || lire("to") ? (
        <Button
          variant="ghost"
          onClick={() => modifier({ from: null, to: null, page: null })}
        >
          Toute l&apos;année
        </Button>
      ) : null}
    </>
  );
}

const titre = (texte: string) => texte.charAt(0).toUpperCase() + texte.slice(1);

const queDesCours = (bilan: Bilan) => {
  const cours = bilan.absent_lessons + bilan.justified_lessons;
  return cours > 0 && cours === bilan.absent + bilan.justified;
};

function ChiffresAssiduite({ bilan }: { bilan: Bilan }) {
  const base = `sur ${pluriel(bilan.total, "statut validé", "statuts validés")}`;
  return (
    <div className="flex flex-col gap-2">
      <ChiffresCles
        chiffres={[
          { libelle: "Taux d'assiduité", valeur: taux(bilan.rate), contexte: base },
          {
            libelle: titre(
              nommerAbsences(bilan.absent, bilan.absent_lessons, "non justifié"),
            ),
            valeur: bilan.absent,
            contexte: "sans justificatif accepté",
          },
          {
            libelle: titre(
              nommerAbsences(bilan.justified, bilan.justified_lessons, "justifié"),
            ),
            valeur: bilan.justified,
            contexte: "par un justificatif accepté ou dès l'appel",
          },
          { libelle: "Retards", valeur: bilan.late, contexte: "comptés présents" },
        ]}
      />
      <p className="text-caption text-texte-2">{DEFINITION}</p>
    </div>
  );
}

/** Onglet « Assiduité » : une classe, ses élèves, ses feuilles. */
export function AssiduiteParClasse() {
  const { annee } = useAnnee();
  const { lire, modifier } = useParametresUrl();
  const classes = useLecture<{ items: RefClasse[] }>(
    annee ? "/academics/classes" : null,
    { parametres: { year_id: annee?.id } },
  );
  const choisie = lire("class_id");
  const { erreur: periodeInvalide } = usePeriode();
  return (
    <EtatLecture
      lecture={classes}
      titreErreur="Les classes n'ont pas pu être chargées."
      estVide={({ items }) => items.length === 0}
      vide={<EmptyState title="Aucune classe ne vous est accessible cette année." />}
    >
      {({ items }) => {
        const classe =
          items.find(({ id }) => id === choisie) ??
          (items.length === 1 ? items[0] : undefined);
        return (
          <div className="flex flex-col gap-8">
            <div className="flex flex-wrap items-end gap-3">
              <FormField id="classe-assiduite" label="Classe" className="w-64">
                {(controle) => (
                  <Select
                    value={classe?.id ?? ""}
                    onValueChange={(valeur) =>
                      modifier({ class_id: valeur, page: null, status: null })
                    }
                  >
                    <SelectTrigger {...controle}>
                      <SelectValue placeholder="Choisir une classe" />
                    </SelectTrigger>
                    <SelectContent>
                      {items.map(({ id, display_name }) => (
                        <SelectItem key={id} value={id}>
                          {display_name}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
              </FormField>
              <ChampsPeriode />
            </div>
            {classe ? (
              periodeInvalide ? null : (
                <Classe key={classe.id} classe={classe} />
              )
            ) : (
              <EmptyState
                title="Choisissez une classe."
                description="Vous verrez le taux d'assiduité de chaque élève et les feuilles d'appel."
              />
            )}
          </div>
        );
      }}
    </EtatLecture>
  );
}

function Classe({ classe }: { classe: RefClasse }) {
  const { bornes } = usePeriode();
  const lecture = useLecture<AssiduiteClasse>(
    `/attendance/classes/${classe.id}/summary`,
    { parametres: bornes, garderPrecedent: true },
  );
  const feuilles = useListe<FeuillePassee>("/attendance/sessions", {
    filtres: ["status"],
    parametres: { class_id: classe.id, ...bornes },
  });
  return (
    <>
      <EtatLecture
        lecture={lecture}
        titreErreur="L'assiduité de la classe n'a pas pu être chargée."
      >
        {(donnees) => (
          <SectionPage
            titre={donnees.class.display_name}
            aide={`${pluriel(donnees.session_count, "appel validé", "appels validés")}, ${plage(donnees.from, donnees.to)}`}
          >
            <ChiffresAssiduite bilan={donnees.summary} />
            {donnees.items.length > 0 ? (
              <Tableau
                legende={`Assiduité des élèves de ${donnees.class.display_name}`}
                className="pt-4"
                lignes={donnees.items}
                cle={(ligne) => ligne.enrollment_id}
                href={(ligne) => lienEleve(ligne.student.id)}
                colonnes={colonnesEleves(queDesCours(donnees.summary))}
              />
            ) : (
              <EmptyState title="Aucun élève sur cette période." />
            )}
          </SectionPage>
        )}
      </EtatLecture>
      <SectionPage titre="Feuilles d'appel">
        <TableauListe
          liste={feuilles}
          legende="Feuilles d'appel de la classe"
          entite={{ singulier: "feuille", pluriel: "feuilles" }}
          filtres={[
            {
              cle: "status",
              libelle: "État",
              options: Object.entries(ETATS_FEUILLE).map(([valeur, libelle]) => ({
                valeur,
                libelle,
              })),
            },
          ]}
          cle={(feuille) => feuille.id}
          href={(feuille) => lienFeuille(feuille.id)}
          colonnes={COLONNES_FEUILLES}
          vide={<EmptyState title="Aucun appel n'a été fait sur cette période." />}
        />
      </SectionPage>
    </>
  );
}

const colonnesEleves = (
  /** Ce que comptent les absences de la classe. */
  parCours: boolean,
): Colonne<AssiduiteClasse["items"][number]>[] => [
  {
    cle: "eleve",
    titre: "Élève",
    rendu: (l) => (
      <span className="flex items-center gap-3">
        <Initiales nom={l.student.display_name} taille="sm" />
        {l.student.display_name}
      </span>
    ),
  },
  {
    cle: "matricule",
    titre: "Matricule",
    secondaire: true,
    mobile: "masquee",
    rendu: (l) => l.student.matricule,
  },
  {
    cle: "absent",
    titre: parCours ? "Cours manqués" : "Absences",
    alignement: "droite",
    mobile: "precision",
    rendu: (l) => l.summary.absent,
  },
  {
    cle: "justified",
    titre: parCours ? "Justifiés" : "Justifiées",
    alignement: "droite",
    mobile: "precision",
    rendu: (l) => l.summary.justified,
  },
  {
    cle: "late",
    titre: "Retards",
    alignement: "droite",
    mobile: "precision",
    rendu: (l) => l.summary.late,
  },
  {
    cle: "rate",
    titre: "Assiduité",
    alignement: "droite",
    mobile: "valeur",
    rendu: ({ summary }) => (
      <span className="inline-flex items-center justify-end gap-3">
        {summary.rate === null ? null : (
          <Avancement
            fait={Number(summary.rate)}
            total={100}
            libelle="Part des appels où l'élève était là"
            className="hidden h-2 w-20 text-encre-menthe lg:flex"
          />
        )}
        <span className="min-w-14 font-semibold">{taux(summary.rate)}</span>
      </span>
    ),
  },
];

const COLONNES_FEUILLES: Colonne<FeuillePassee>[] = [
  { cle: "date", titre: "Date", rendu: (f) => formatDate(f.date) },
  { cle: "seance", titre: "Moment", rendu: nommerSeance },
  { cle: "bilan", titre: "Présences", rendu: (f) => resumer(f) },
  {
    cle: "auteur",
    titre: "Appel fait par",
    mobile: "precision",
    rendu: (f) => f.taken_by?.label ?? "",
  },
  {
    cle: "status",
    titre: "État",
    mobile: "valeur",
    rendu: (f) => <Statut>{ETATS_FEUILLE[f.status]}</Statut>,
  },
];

function useHistorique(id: string) {
  const { lire } = useParametresUrl();
  const { bornes } = usePeriode();
  return useLecture<HistoriqueEleve>(`/attendance/students/${id}/history`, {
    parametres: { ...bornes, status: lire("status") },
    garderPrecedent: true,
  });
}

const ETAT_HISTORIQUE = {
  titreErreur: "L'assiduité de l'élève n'a pas pu être chargée.",
  chargement: (
    <SkeletonTable rows={8} columns={4} label="Chargement de l'assiduité…" />
  ),
};

/** Page d'un élève : bilan et chaque appel validé. */
export function AssiduiteEleve({ id }: { id: string }) {
  const lecture = useHistorique(id);
  return (
    <CorpsPage>
      <EtatLecture lecture={lecture} {...ETAT_HISTORIQUE}>
        {(donnees) => (
          <>
            <EntetePage
              titre={donnees.student.display_name}
              avant={
                <Initiales nom={donnees.student.display_name} taille="lg" />
              }
              contexte={[
                donnees.student.matricule,
                "Assiduité",
                plage(donnees.from, donnees.to),
              ]}
            />
            <Historique donnees={donnees} />
          </>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}

/** Même contenu, sans en-tête : onglet de la fiche élève. */
export function OngletAssiduite({ id }: { id: string }) {
  const lecture = useHistorique(id);
  return (
    <EtatLecture lecture={lecture} {...ETAT_HISTORIQUE}>
      {(donnees) => (
        <div className="flex flex-col gap-6">
          <Historique donnees={donnees} />
        </div>
      )}
    </EtatLecture>
  );
}

function Historique({ donnees }: { donnees: HistoriqueEleve }) {
  const { lire, modifier } = useParametresUrl();
  const { erreur: periodeInvalide } = usePeriode();
  const statut = lire("status");
  const { student, summary, records } = donnees;
  return (
    <>
      <ChiffresAssiduite bilan={summary} />
      <SectionPage titre="Appels validés">
        <div className="flex flex-wrap items-end gap-3">
          <MenuFiltre
            filtre={{
              cle: "status",
              libelle: "Statut",
              options: Object.entries(STATUTS).map(([valeur, s]) => ({
                valeur,
                libelle: s.libelle,
              })),
            }}
            valeur={statut}
            surChangement={(valeur) => modifier({ status: valeur })}
          />
          <ChampsPeriode />
        </div>
        {records.some(({ counted }) => !counted) ? (
          <p className="max-w-texte text-small text-texte-2">
            Une journée ne se compte qu&apos;une fois. Quand l&apos;appel de la
            journée a été fait, les cours du même jour restent ici, hors total.
          </p>
        ) : null}
        {periodeInvalide ? null : records.length > 0 ? (
          <Tableau
            legende={`Appels validés de ${student.display_name}`}
            lignes={records}
            cle={(appel) => appel.session_id}
            href={(appel) => lienFeuille(appel.session_id)}
            colonnes={COLONNES_APPELS}
          />
        ) : (
          <EmptyState
            title={
              statut
                ? "Aucun appel ne porte ce statut sur cette période."
                : "Aucun appel validé sur cette période."
            }
          />
        )}
      </SectionPage>
    </>
  );
}

const COLONNES_APPELS: Colonne<HistoriqueEleve["records"][number]>[] = [
  { cle: "date", titre: "Date", rendu: (a) => formatDate(a.date) },
  {
    cle: "seance",
    titre: "Moment",
    rendu: (a) => (
      <>
        {nommerSeance(a)}
        {a.counted ? null : (
          <span className="text-texte-2"> · hors total</span>
        )}
      </>
    ),
  },
  {
    cle: "classe",
    titre: "Classe",
    secondaire: true,
    mobile: "masquee",
    rendu: (a) => a.class.display_name,
  },
  {
    cle: "statut",
    titre: "Statut",
    mobile: "valeur",
    rendu: ({ status, minutes_late }) => (
      <Statut ton={STATUTS[status].ton} icone={STATUTS[status].icone}>
        {decrireStatut(status, minutes_late)}
      </Statut>
    ),
  },
  { cle: "note", titre: "Remarque", rendu: (a) => a.note ?? "" },
];
