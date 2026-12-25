"use client";

/** Emploi du temps d'une classe : lecture, élaboration, publication. */

import * as React from "react";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { History, Trash2 } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { BoutonImprimer } from "@/components/patterns/apercu-document";
import { BarreActions } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  cleLecture,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import { formatDate, formatTime } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { CoursAffiche, resumeDuCours, type SignalCase } from "./cours-affiche";
import { EditionCase } from "./edition-case";
import {
  GrilleSemaine,
  focaliserCase,
  focaliserGrille,
} from "./grille-semaine";
import { FeuilleImprimee } from "./impression";
import { DialoguePublication } from "./publication";
import { coursParCreneau } from "./semaine";
import { Signalements, compter } from "./signalements";
import type { CoursPlanifie, Creneau, Grille, VueClasse } from "./types";
import { Versions } from "./versions";
import { Volumes } from "./volumes";

export const LIEN_PAGE = "/scolarite/emploi-du-temps";
const PARENT = { href: `${LIEN_PAGE}?vue=classe`, libelle: "Emploi du temps" };
/** Dans l'adresse : l'emploi du temps de toute l'année, pas celui du moment. */
const ANNEE = "annee";
/** La grille rendue par une écriture est à jour : ne pas la relire aussitôt. */
const FRAICHEUR_BROUILLON = 30_000;

const cheminClasse = (id: string) => `/timetable/classes/${id}`;
/** Sans période dans l'adresse, le serveur rend celui en vigueur aujourd'hui. */
const parametresPubliee = (periode: string | null) => ({
  period_id: periode === ANNEE ? "year" : (periode ?? undefined),
});
const parametresBrouillon = (periode: string | undefined) => ({
  status: "draft",
  period_id: periode,
});

function etatVersion(vue: VueClasse): string | null {
  if (vue.status === "published" && vue.published_at) {
    return `Publié le ${formatDate(vue.published_at)}`;
  }
  if (vue.status === "archived") return "Version archivée";
  return vue.status === "draft" ? "Brouillon" : null;
}

/** Signal de chaque case, tiré des conflits et anomalies du serveur. */
function signaux(vue: VueClasse): ReadonlyMap<string, SignalCase> {
  const parCours = new Map<string, SignalCase>();
  for (const conflit of vue.conflicts ?? []) {
    if (conflit.blocking || !parCours.has(conflit.entry_id)) {
      parCours.set(conflit.entry_id, conflit.blocking ? "bloquant" : "signale");
    }
  }
  return parCours;
}

function Semaine({
  vue,
  surOuverture,
  surRetrait,
}: {
  vue: VueClasse;
  surOuverture?: (creneau: Creneau) => void;
  surRetrait?: (cours: CoursPlanifie) => void;
}) {
  const planifies = coursParCreneau(vue.entries);
  const parCours = signaux(vue);
  return (
    <GrilleSemaine
      legende={`Emploi du temps de ${vue.class.display_name}`}
      creneaux={vue.slots}
      contenu={(creneau) => {
        const cours = planifies.get(creneau.id);
        return cours ? (
          <CoursAffiche
            cours={cours}
            angle="classe"
            signal={parCours.get(cours.id)}
          />
        ) : null;
      }}
      description={(creneau) => {
        const cours = planifies.get(creneau.id);
        return resumeDuCours(cours, "classe", cours && parCours.get(cours.id));
      }}
      surOuverture={surOuverture}
      surRetrait={
        surRetrait &&
        ((creneau) => {
          const cours = planifies.get(creneau.id);
          if (cours) surRetrait(cours);
        })
      }
    />
  );
}

function SansCreneaux() {
  const { peut } = usePermissions();
  return (
    <EmptyState
      title="Aucun créneau horaire n'est défini pour ce niveau."
      description="L'emploi du temps se construit sur les heures de cours de la semaine."
      action={
        peut("academic.timetable_slot.manage") ? (
          <Button asChild>
            <Link href="/configuration/salles">Définir les horaires</Link>
          </Button>
        ) : undefined
      }
    />
  );
}

/** Écritures du brouillon : la réponse remplace la grille sans relecture. */
function useBrouillon(classe: string, periode: string | null) {
  const client = useQueryClient();
  const invalider = useInvalider();
  const chemin = cheminClasse(classe);
  const adopter = React.useCallback(
    async (vue: VueClasse) => {
      // Une lecture partie avant l'écriture effacerait le cours en arrivant.
      await client.cancelQueries({ queryKey: cleLecture(chemin) });
      const enBrouillon = vue.status === "draft";
      if (enBrouillon) {
        client.setQueryData(
          cleLecture(chemin, parametresBrouillon(vue.period?.id)),
          vue,
        );
      }
      client.setQueryData<VueClasse>(
        cleLecture(chemin, parametresPubliee(periode)),
        (avant) =>
          enBrouillon
            ? avant && { ...avant, draft: vue.draft, grids: vue.grids }
            : vue,
      );
      void invalider("/timetable/overview");
    },
    [client, chemin, periode, invalider],
  );
  const relire = React.useCallback(
    () => invalider(chemin, "/timetable/overview"),
    [invalider, chemin],
  );
  return { adopter, relire };
}

function Elaboration({
  vue,
  prendreFocus,
  surAdoption,
  surRelecture,
  surPublication,
}: {
  vue: VueClasse;
  /** Ouverte par un bouton, qui disparaît : le clavier continue ici. */
  prendreFocus: boolean;
  surAdoption: (vue: VueClasse) => void;
  surRelecture: () => void;
  surPublication: (vue: VueClasse) => void;
}) {
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState<Creneau | null>(null);
  const [recapitulatif, setRecapitulatif] = React.useState(false);
  React.useEffect(() => {
    if (prendreFocus) focaliserGrille();
  }, [prendreFocus]);
  const planifies = coursParCreneau(vue.entries);
  const retirer = useEcriture<CoursPlanifie, VueClasse>({
    methode: "DELETE",
    chemin: (cours) =>
      `/timetable/entries/${cours.id}${vue.status === "draft" ? `?version=${vue.version}` : ""}`,
    corps: () => undefined,
    apresSucces: (suivante) => {
      setOuvert(null);
      surAdoption(suivante);
    },
  });
  const conflits = vue.conflicts ?? [];
  const anomalies = vue.issues ?? [];
  const aRegler =
    conflits.filter((c) => c.blocking).length + anomalies.length;
  const resume = [
    `${compter(vue.entries.length, "séance placée", "séances placées")} sur ${vue.slots.length}`,
    aRegler > 0
      ? compter(aRegler, "point à régler", "points à régler")
      : null,
    vue.status === "draft" && vue.draft
      ? `Brouillon enregistré à ${formatTime(vue.draft.updated_at)}`
      : "Aucune modification",
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <>
      {retirer.error && ouvert === null ? (
        <AlerteErreur
          titre={retirer.error.message}
          requestId={retirer.error.requestId}
          action={
            retirer.error.code === "VERSION_CONFLICT" ? (
              <Button
                variant="secondary"
                onClick={() => {
                  retirer.reset();
                  surRelecture();
                }}
              >
                Recharger la grille
              </Button>
            ) : undefined
          }
        />
      ) : null}
      <Signalements
        conflits={conflits}
        anomalies={anomalies}
        surVoir={focaliserCase}
        creneauDuCours={(id) =>
          vue.entries.find((cours) => cours.id === id)?.slot_id
        }
      />
      <p className="text-small text-texte-2">
        Choisissez une case pour y placer un cours.
        {/* Sous 768 px, un jour à la fois : pas de grille où se déplacer. */}
        <span className="max-md:hidden">
          {" "}
          Au clavier : flèches pour vous déplacer, Entrée pour ouvrir, Suppr
          pour retirer.
        </span>
      </p>
      <Semaine
        vue={vue}
        surOuverture={setOuvert}
        surRetrait={(cours) => retirer.mutate(cours)}
      />
      <Volumes cours={vue.courses ?? []} />
      <BarreActions resume={resume}>
        {peut("timetable.publish") ? (
          <Button
            // Rien à publier tant que la version en vigueur n'a pas changé.
            disabled={vue.status !== "draft"}
            onClick={() => setRecapitulatif(true)}
          >
            Vérifier et publier
          </Button>
        ) : null}
      </BarreActions>
      <EditionCase
        vue={vue}
        creneau={ouvert}
        planifies={planifies}
        surFermeture={() => {
          retirer.reset();
          setOuvert(null);
        }}
        surRelecture={() => {
          setOuvert(null);
          surRelecture();
        }}
        retrait={{ enCours: retirer.isPending, erreur: retirer.error }}
        surEnregistrement={(suivante) => {
          setOuvert(null);
          surAdoption(suivante);
        }}
        surRetrait={(cours) => retirer.mutate(cours)}
      />
      <DialoguePublication
        classe={vue.class}
        periode={vue.period}
        ouvert={recapitulatif}
        surFermeture={() => setRecapitulatif(false)}
        surPublication={(publiee) => {
          setRecapitulatif(false);
          surPublication(publiee);
        }}
      />
    </>
  );
}

/** « Semestre 2 » tel qu'on le nomme dans une phrase ou une liste. */
const nomDe = (grille: Grille) => grille.period?.name ?? "Toute l'année";

function etatDe(grille: Grille): string | null {
  if (grille.in_force) return "en vigueur";
  if (grille.draft) return "brouillon";
  return grille.published ? "publié" : null;
}

/** L'année ou l'une de ses périodes, et celui qui s'applique aujourd'hui. */
function ChoixPeriode({
  grilles,
  valeur,
  surChangement,
}: {
  grilles: readonly Grille[];
  valeur: string;
  surChangement: (valeur: string) => void;
}) {
  const enVigueur = grilles.find((grille) => grille.in_force);
  const choisie = grilles.find((g) => (g.period?.id ?? ANNEE) === valeur);
  const parPeriode = grilles.some((g) => g.period !== null && g.published);
  return (
    <>
      <Select value={valeur} onValueChange={surChangement}>
        <SelectTrigger
          aria-label="Période"
          className="w-full rounded-full md:w-auto md:max-w-full"
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {grilles.map((grille) => (
            <SelectItem
              key={grille.period?.id ?? ANNEE}
              value={grille.period?.id ?? ANNEE}
            >
              {[nomDe(grille), etatDe(grille)].filter(Boolean).join(" · ")}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {parPeriode && enVigueur ? (
        <p className="text-small text-texte-2">
          Aujourd&apos;hui :{" "}
          <span className="font-semibold text-texte-1">{nomDe(enVigueur)}</span>
        </p>
      ) : null}
      {choisie?.closed && choisie.published ? (
        <p className="text-small text-texte-2">
          Période clôturée, non modifiable.
        </p>
      ) : null}
    </>
  );
}

/** Une période sans emploi du temps à elle : lequel elle suit, et comment en changer. */
function SansGrillePropre({
  vue,
  surCopie,
  surRelecture,
  surElaboration,
}: {
  vue: VueClasse & { period: NonNullable<VueClasse["period"]> };
  surCopie: (vue: VueClasse) => void;
  /** Quelqu'un d'autre vient d'ouvrir un brouillon pour cette période. */
  surRelecture: () => void;
  surElaboration: () => void;
}) {
  const { period: periode, grids: grilles = [] } = vue;
  const grille = grilles.find((g) => g.period?.id === periode.id);
  const parente = grilles.find((g) => g.period?.id === grille?.parent_id);
  const copier = useEcriture<void, VueClasse>({
    chemin: `${cheminClasse(vue.class.id)}/draft`,
    corps: () => ({ period_id: periode.id }),
    apresSucces: surCopie,
  });
  const suivi =
    grille?.follows === "parent" ? parente?.period?.name : "l'année";
  if (!grille?.follows) {
    return (
      <EmptyState
        title={`${periode.name} n'a pas encore d'emploi du temps.`}
        description={vue.editable ? undefined : "Cette période est clôturée."}
        action={
          vue.editable ? (
            <Button onClick={surElaboration}>
              Établir l&apos;emploi du temps
            </Button>
          ) : undefined
        }
      />
    );
  }
  return (
    <>
      {copier.error ? (
        <AlerteErreur
          titre={copier.error.message}
          requestId={copier.error.requestId}
          action={
            copier.error.statut === 409 ? (
              <Button variant="secondary" onClick={surRelecture}>
                Recharger
              </Button>
            ) : undefined
          }
        />
      ) : null}
      <EmptyState
        title={`${periode.name} suit l'emploi du temps de ${suivi}.`}
        description={
          vue.editable
            ? `Donnez-lui le sien si les cours changent du ${formatDate(periode.start_date)} au ${formatDate(periode.end_date)}.`
            : "Cette période est clôturée."
        }
        action={
          vue.editable ? (
            <span className="flex flex-wrap justify-center gap-2">
              <Button
                loading={copier.isPending}
                loadingText="Copie…"
                onClick={() => copier.mutate()}
              >
                Partir d&apos;une copie
              </Button>
              <Button
                variant="secondary"
                disabled={copier.isPending}
                onClick={surElaboration}
              >
                Partir de zéro
              </Button>
            </span>
          ) : undefined
        }
      />
    </>
  );
}

export function VueDeClasse({
  id,
  periode,
  surPeriode,
  edition,
  surEdition,
  selecteur,
}: {
  id: string;
  /** Période demandée, `annee`, ou `null` : celui en vigueur aujourd'hui. */
  periode: string | null;
  surPeriode: (periode: string) => void;
  edition: boolean;
  surEdition: (active: boolean) => void;
  /** Choix de la vue et de la classe, sous l'en-tête. */
  selecteur: React.ReactNode;
}) {
  const publiee = useLecture<VueClasse>(cheminClasse(id), {
    parametres: parametresPubliee(periode),
    // Le choix de la période reste en place pendant qu'elle se charge.
    garderPrecedent: true,
  });
  const brouillon = useLecture<VueClasse>(
    edition && publiee.data?.draft ? cheminClasse(id) : null,
    {
      parametres: parametresBrouillon(publiee.data?.period?.id),
      fraicheur: FRAICHEUR_BROUILLON,
    },
  );
  const [archive, setArchive] = React.useState<number | null>(null);
  const ancienne = useLecture<VueClasse>(
    archive === null ? null : cheminClasse(id),
    { parametres: { revision: archive } },
  );
  const [versions, setVersions] = React.useState(false);
  const [parBouton, setParBouton] = React.useState(false);
  const elaborer = () => {
    setParBouton(true);
    surEdition(true);
  };
  const [abandon, setAbandon] = React.useState(false);
  const { adopter, relire } = useBrouillon(id, periode);
  const abandonner = useEcriture<void, VueClasse>({
    methode: "DELETE",
    chemin: `${cheminClasse(id)}/draft${publiee.data?.period ? `?period_id=${publiee.data.period.id}` : ""}`,
    corps: () => undefined,
    succes: "Brouillon abandonné.",
    apresSucces: (vue) => {
      setAbandon(false);
      void adopter(vue);
      surEdition(false);
    },
  });

  const base = publiee.data;
  // La période choisie n'est pas encore lue : `base` est celle d'avant, à ne
  // plus montrer ni modifier.
  const enAttente = publiee.isPlaceholderData;
  const gerable = Boolean(base?.courses && base.editable) && !enAttente;
  const enEdition = edition && gerable;
  const lecture =
    archive !== null
      ? ancienne
      : enEdition && base?.draft
        ? brouillon
        : enAttente
          ? { ...publiee, data: undefined }
          : publiee;
  const vue = lecture.data;
  const titre = base?.class.display_name ?? "Emploi du temps";
  const mention = vue
    ? [
        vue.academic_year.name,
        // Réservé à qui l'élabore : une famille lit simplement l'actuel.
        vue.grids ? (vue.period?.name ?? null) : null,
        vue.revision ? `Version ${vue.revision}` : null,
        etatVersion(vue),
      ]
    : [];

  return (
    <>
      <EntetePage
        titre={titre}
        parent={PARENT}
        contexte={
          archive !== null
            ? mention
            : enEdition
              ? [
                  base?.academic_year.name,
                  base?.period?.name,
                  "Modification en cours",
                ]
              : mention
        }
        actions={
          <>
            {enEdition ? (
              <Button variant="secondary" onClick={() => surEdition(false)}>
                Terminer
              </Button>
            ) : vue && vue.entries.length > 0 ? (
              <BoutonImprimer />
            ) : null}
            {!enEdition &&
            archive === null &&
            gerable &&
            base &&
            base.entries.length > 0 ? (
              <Button onClick={elaborer}>
                {base.draft ? "Reprendre le brouillon" : "Modifier"}
              </Button>
            ) : null}
            {base?.courses ? (
              <MenuActions
                contour
                libelle="Autres actions"
                actions={[
                  {
                    libelle: "Versions",
                    icone: History,
                    surChoix: () => setVersions(true),
                  },
                  gerable &&
                    base.draft && {
                      libelle: "Abandonner le brouillon",
                      icone: Trash2,
                      destructive: true,
                      surChoix: () => setAbandon(true),
                    },
                ]}
              />
            ) : null}
          </>
        }
      />
      {base?.grids && base.grids.length > 1 ? (
        <div className="sans-impression flex flex-wrap items-center gap-x-4 gap-y-3">
          {selecteur}
          <ChoixPeriode
            grilles={base.grids}
            valeur={periode ?? base.period?.id ?? ANNEE}
            surChangement={(choisie) => {
              setArchive(null);
              // Chaque période a son brouillon : on le reprend par son bouton.
              surEdition(false);
              surPeriode(choisie);
            }}
          />
        </div>
      ) : (
        selecteur
      )}
      {archive !== null ? (
        <Alerte
          titre={`Vous consultez la version ${archive}.`}
          action={
            <Button variant="secondary" onClick={() => setArchive(null)}>
              Revenir à la version actuelle
            </Button>
          }
        />
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="L'emploi du temps n'a pas pu être chargé."
        chargement={
          <SkeletonTable rows={8} label="Chargement de l'emploi du temps…" />
        }
      >
        {(donnees) => {
          if (donnees.slots.length === 0) return <SansCreneaux />;
          if (enEdition && archive === null) {
            return (
              <Elaboration
                vue={donnees}
                prendreFocus={parBouton}
                surAdoption={(suivante) => void adopter(suivante)}
                surRelecture={() => void relire()}
                surPublication={(suivante) => {
                  void adopter(suivante);
                  surEdition(false);
                }}
              />
            );
          }
          const { period } = donnees;
          if (
            donnees.entries.length === 0 &&
            period &&
            donnees.grids &&
            !donnees.draft
          ) {
            return (
              <SansGrillePropre
                vue={{ ...donnees, period }}
                surCopie={(copie) => {
                  void adopter(copie);
                  elaborer();
                }}
                surRelecture={() => void relire()}
                surElaboration={elaborer}
              />
            );
          }
          if (donnees.entries.length === 0) {
            return (
              <EmptyState
                title="L'emploi du temps de cette classe n'est pas encore publié."
                description={
                  gerable
                    ? undefined
                    : "Il apparaîtra ici dès sa publication par la direction."
                }
                action={
                  gerable ? (
                    <Button onClick={elaborer}>
                      {base?.draft
                        ? "Reprendre le brouillon"
                        : "Établir l'emploi du temps"}
                    </Button>
                  ) : undefined
                }
              />
            );
          }
          return (
            <>
              {donnees.issues && donnees.issues.length > 0 && gerable ? (
                <Alerte
                  ton="attention"
                  titre="La version publiée n'est plus à jour."
                  className="sans-impression"
                  action={
                    <Button variant="secondary" onClick={elaborer}>
                      Corriger et republier
                    </Button>
                  }
                >
                  <ul>
                    {donnees.issues.map((anomalie) => (
                      <li key={anomalie.message}>{anomalie.message}</li>
                    ))}
                  </ul>
                </Alerte>
              ) : null}
              <FeuilleImprimee
                titre={donnees.class.display_name}
                mention={mention.filter(Boolean).join(" · ")}
              />
              <Semaine vue={donnees} />
            </>
          );
        }}
      </EtatLecture>
      {base ? (
        <Versions
          classe={base.class}
          ouvert={versions}
          surFermeture={() => setVersions(false)}
          surChoix={(version) => {
            setVersions(false);
            setArchive(version.status === "archived" ? version.revision : null);
            surPeriode(version.period?.id ?? ANNEE);
            surEdition(version.status === "draft");
          }}
        />
      ) : null}
      <ConfirmDialog
        open={abandon}
        onOpenChange={(suivant) => {
          abandonner.reset();
          setAbandon(suivant);
        }}
        title="Abandonner le brouillon ?"
        description={
          base && base.entries.length > 0
            ? "Les modifications non publiées seront perdues. La version publiée reste en vigueur."
            : "Tous les cours placés dans ce brouillon seront retirés."
        }
        confirmLabel="Abandonner le brouillon"
        variant="destructive"
        loading={abandonner.isPending}
        loadingLabel="Suppression…"
        error={abandonner.error?.message}
        onConfirm={() => abandonner.mutate()}
      />
    </>
  );
}
