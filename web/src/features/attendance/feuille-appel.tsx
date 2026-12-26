"use client";

/**
 * Feuille d'appel (UX-ATT-02, UX-ATT-03) : saisie, validation, correction
 * motivée et verrouillage. L'enseignant marque les exceptions ; les élèves
 * restants sont notés présents d'un seul geste, qu'il confirme.
 */

import * as React from "react";
import { CircleCheck, Lock, Pencil } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { AlerteErreur } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut, StatusBadge } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { GrilleAppel } from "@/features/attendance/grille-appel";
import {
  ETATS_FEUILLE,
  STATUTS,
  decrireStatut,
  jourLong,
  pluriel,
  resumer,
  situerSeance,
} from "@/features/attendance/libelles";
import { lienJournee } from "@/features/attendance/liens";
import { RegistreClasse } from "@/features/attendance/registre";
import type {
  Conflit,
  Feuille,
  LigneFeuille,
  StatutPresence,
} from "@/features/attendance/types";
import { PhotoEleve, usePhotosDeClasse } from "@/features/eleves/photo-eleve";
import { ErreurApi, useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import { formatDateHeure, formatTime } from "@/lib/format";

type Saisie = { status: StatutPresence; minutes: string; note: string };
type Saisies = Readonly<Record<string, Saisie>>;
type LigneEnvoyee = {
  enrollment_id: string;
  status: StatutPresence;
  minutes_late: number | null;
  note: string | null;
  version: number | null;
};
type Envoi = { records: LigneEnvoyee[]; reason?: string };

const MINUTES_INVALIDES = "Indiquez entre 1 et 480 minutes, ou laissez vide.";
const idMinutes = (inscription: string) => `minutes-${inscription}`;

function depuisServeur(ligne: LigneFeuille): Saisie | null {
  if (!ligne.status) return null;
  return {
    status: ligne.status,
    minutes: ligne.minutes_late === null ? "" : String(ligne.minutes_late),
    note: ligne.note ?? "",
  };
}

function minutesValides({ status, minutes }: Saisie): boolean {
  if (status !== "late" || minutes.trim() === "") return true;
  const nombre = Number(minutes);
  return Number.isInteger(nombre) && nombre >= 1 && nombre <= 480;
}

function enEnvoi(ligne: LigneFeuille, saisie: Saisie): LigneEnvoyee {
  const minutes = saisie.status === "late" ? saisie.minutes.trim() : "";
  return {
    enrollment_id: ligne.enrollment_id,
    status: saisie.status,
    minutes_late: minutes === "" ? null : Number(minutes),
    note: saisie.note.trim() || null,
    version: ligne.version,
  };
}

function differe(ligne: LigneFeuille, saisie: Saisie): boolean {
  const envoi = enEnvoi(ligne, saisie);
  return (
    envoi.status !== ligne.status ||
    envoi.minutes_late !== ligne.minutes_late ||
    envoi.note !== ligne.note
  );
}

export function FeuilleAppel({ id }: { id: string }) {
  const lecture = useLecture<Feuille>(`/attendance/sessions/${id}`);
  return (
    <CorpsPage>
      <EtatLecture
        lecture={lecture}
        titreErreur="La feuille d'appel n'a pas pu être chargée."
        chargement={
          <SkeletonTable
            rows={10}
            columns={2}
            label="Chargement de la feuille d'appel…"
          />
        }
      >
        {(feuille) => <Contenu key={feuille.id} feuille={feuille} />}
      </EtatLecture>
    </CorpsPage>
  );
}

function Contenu({ feuille }: { feuille: Feuille }) {
  const chemin = `/attendance/sessions/${feuille.id}`;
  const [saisies, setSaisies] = React.useState<Saisies>({});
  const [avantTout, setAvantTout] = React.useState<Saisies | null>(null);
  const [correction, setCorrection] = React.useState(false);
  const [conflits, setConflits] = React.useState<Conflit[]>([]);
  const [enregistreA, setEnregistreA] = React.useState<Date | null>(null);
  const [dialogue, setDialogue] = React.useState<
    "restants" | "motif" | "verrou" | null
  >(null);
  const refConflits = React.useRef<HTMLDivElement>(null);
  const invalider = useInvalider();
  const photos = usePhotosDeClasse(feuille.class.id);

  const enregistrer = useEcriture<Envoi, Feuille>({
    methode: "PUT",
    chemin: `${chemin}/records`,
    invalide: ["/attendance"],
  });
  const trancher = useEcriture<
    Partial<LigneEnvoyee> & { decision: "server" | "client" }
  >({ chemin: `${chemin}/conflicts` });
  const valider = useEcriture<void, Feuille>({
    chemin: `${chemin}/submit`,
    invalide: ["/attendance"],
    succes: "Appel validé.",
  });
  const verrouiller = useEcriture<void, Feuille>({
    chemin: `${chemin}/lock`,
    invalide: ["/attendance"],
    succes: "Feuille verrouillée.",
    apresSucces: () => setDialogue(null),
  });

  const ouverte = feuille.status === "open";
  const saisissable = feuille.editable && (ouverte || correction);
  const lignes = feuille.records.map((ligne) => {
    const saisie = saisies[ligne.enrollment_id];
    const retenue = saisie ?? depuisServeur(ligne);
    return {
      ligne,
      retenue,
      modifiee: saisie !== undefined && differe(ligne, saisie),
    };
  });
  // Un élève parti depuis garde sa présence ; elle ne se corrige plus ici.
  const appelables = lignes.filter(({ ligne }) => ligne.expected);
  const partis = lignes.length - appelables.length;
  const modifiees = lignes.filter((element) => element.modifiee);
  const manquants = lignes.filter(
    ({ ligne, retenue }) => ligne.expected && retenue === null,
  );
  const compter = (statut: StatutPresence) =>
    lignes.filter(({ retenue }) => retenue?.status === statut).length;
  const justifies = compter("absent_justified");
  const bilan = {
    present: compter("present"),
    absent: compter("absent") + justifies,
    justified: justifies,
    late: compter("late"),
  };
  const enCours = enregistrer.isPending || valider.isPending;
  useAvertissementSortie(modifiees.length > 0);

  function saisir(id: string, changement: Partial<Saisie>) {
    setAvantTout(null);
    setSaisies((avant) => {
      const ligne = feuille.records.find((l) => l.enrollment_id === id);
      const actuelle = avant[id] ??
        (ligne && depuisServeur(ligne)) ?? {
          status: "present" as const,
          minutes: "",
          note: "",
        };
      return { ...avant, [id]: { ...actuelle, ...changement } };
    });
  }

  function toutPresent() {
    setAvantTout(saisies);
    setSaisies({ ...saisies, ...Object.fromEntries(presents()) });
  }

  /** Élèves sans statut, notés présents. */
  function presents(): [string, Saisie][] {
    return manquants.map(({ ligne }) => [
      ligne.enrollment_id,
      { status: "present", minutes: "", note: "" },
    ]);
  }

  function abandonner() {
    setSaisies({});
    setAvantTout(null);
    setConflits([]);
    setCorrection(false);
    enregistrer.reset();
  }

  /** Rend `false` si un champ ou un conflit reste à régler avant l'envoi. */
  function pretAEnvoyer(): boolean {
    if (conflits.length > 0) {
      refConflits.current?.focus();
      return false;
    }
    const aCorriger = modifiees.find(
      ({ retenue }) => retenue && !minutesValides(retenue),
    );
    if (!aCorriger) return true;
    // Le champ est souvent loin de la barre d'actions, donc hors de l'écran.
    const champ = document.getElementById(
      idMinutes(aCorriger.ligne.enrollment_id),
    );
    champ?.scrollIntoView({ block: "center" });
    champ?.focus({ preventScroll: true });
    return false;
  }

  async function envoyer(motif?: string, completer = false): Promise<void> {
    const restants = new Map(completer ? presents() : []);
    const records = lignes.flatMap(({ ligne, retenue, modifiee }) => {
      const valeur = modifiee ? retenue : restants.get(ligne.enrollment_id);
      return valeur ? [enEnvoi(ligne, valeur)] : [];
    });
    if (records.length === 0) return;
    try {
      await enregistrer.mutateAsync({ records, reason: motif });
      setSaisies({});
      setAvantTout(null);
      setEnregistreA(new Date());
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "VERSION_CONFLICT") {
        // La saisie reste à l'écran ; la relecture apporte les versions à jour.
        await invalider(chemin);
        const donnees = erreur.data as { conflicts?: Conflit[] } | undefined;
        setConflits(donnees?.conflicts ?? []);
      }
      throw erreur;
    }
  }

  /**
   * Le choix entre les deux saisies s'écrit au journal, quel qu'il soit. Sans cette
   * trace (réseau coupé), le conflit reste à régler.
   */
  async function regler(id: string, decision: "server" | "client") {
    const trouvee = lignes.find(({ ligne }) => ligne.enrollment_id === id);
    const mienne = saisies[id];
    if (trouvee && mienne) {
      const envoi: Partial<LigneEnvoyee> = enEnvoi(trouvee.ligne, mienne);
      delete envoi.version;
      try {
        await trancher.mutateAsync({ ...envoi, decision });
      } catch {
        return; // L'échec s'affiche dans la page.
      }
    }
    if (decision === "server") {
      setSaisies((avant) =>
        Object.fromEntries(Object.entries(avant).filter(([cle]) => cle !== id)),
      );
    }
    setConflits((avant) => avant.filter((c) => c.enrollment_id !== id));
  }

  async function validerAppel(completer: boolean) {
    if (!pretAEnvoyer()) return;
    try {
      await envoyer(undefined, completer);
      await valider.mutateAsync();
    } catch {
      // L'échec s'affiche dans la page.
    } finally {
      setDialogue(null);
    }
  }

  // Un conflit a son propre panneau, où il se règle.
  const echec = [valider.error, enregistrer.error, trancher.error].find(
    (erreur) => erreur && erreur.code !== "VERSION_CONFLICT",
  );

  return (
    <>
      <EntetePage
        titre={feuille.class.display_name}
        parent={{ href: lienJournee(feuille), libelle: "Présences" }}
        contexte={[
          <span key="jour" className="first-letter:uppercase">
            {jourLong(feuille.date)}
          </span>,
          ...situerSeance(feuille),
          // En saisie, le bilan est dans la barre basse.
          saisissable
            ? pluriel(feuille.records.length, "élève", "élèves")
            : resumer(bilan, manquants.length),
          ouverte ? (
            ETATS_FEUILLE.open
          ) : (
            <StatusBadge
              tone={feuille.status === "locked" ? "neutral" : "success"}
              icon={feuille.status === "locked" ? Lock : CircleCheck}
            >
              {ETATS_FEUILLE[feuille.status]}
            </StatusBadge>
          ),
        ]}
        // Pendant la saisie, toute la hauteur va aux élèves.
        actions={
          saisissable ? undefined : (
            <>
              {feuille.editable ? (
                <Button variant="secondary" onClick={() => setCorrection(true)}>
                  <Pencil aria-hidden="true" className="size-4.5" />
                  Corriger
                </Button>
              ) : null}
              <MenuActions
                libelle="Autres actions sur cette feuille"
                contour
                actions={[
                  {
                    libelle: "Assiduité de la classe",
                    href: `/scolarite/presences?onglet=assiduite&class_id=${feuille.class.id}`,
                  },
                  feuille.lockable && {
                    libelle: "Verrouiller la feuille",
                    icone: Lock,
                    surChoix: () => setDialogue("verrou"),
                  },
                ]}
              />
            </>
          )
        }
      />

      {echec ? (
        <AlerteErreur
          titre={echec.message}
          details={echec.details}
          requestId={echec.requestId}
        />
      ) : null}
      {conflits.length > 0 ? (
        <PanneauConflits
          ref={refConflits}
          conflits={conflits}
          lignes={feuille.records}
          saisies={saisies}
          occupe={trancher.isPending}
          surServeur={(id) => void regler(id, "server")}
          surSaisie={(id) => void regler(id, "client")}
        />
      ) : null}

      {feuille.records.length === 0 ? (
        <EmptyState
          title="Aucun élève n'est inscrit dans cette classe à cette date."
          description="Vérifiez les inscriptions de la classe, ou choisissez une autre date."
        />
      ) : saisissable ? (
        <div className="flex flex-col gap-3">
          <div className="flex max-w-4xl items-center justify-between gap-4">
            <p className="text-caption text-texte-2 pointer-coarse:hidden">
              Au clavier : P, A, R ou J (absence justifiée) note l&apos;élève et
              passe au suivant ; les flèches ↑ et ↓ changent d&apos;élève.
            </p>
            {avantTout ? (
              <Button
                variant="secondary"
                onClick={() => {
                  setSaisies(avantTout);
                  setAvantTout(null);
                }}
              >
                Annuler « Tout présent »
              </Button>
            ) : ouverte || manquants.length > 0 ? (
              // Reste en place une fois l'appel complet : la liste ne bouge pas.
              <Button
                variant="secondary"
                disabled={enCours || manquants.length === 0}
                onClick={toutPresent}
              >
                Tout présent
              </Button>
            ) : null}
          </div>
          <GrilleAppel
            legende={`Appel de ${feuille.class.display_name}`}
            lignes={appelables.map(({ ligne, retenue }) => ({
              id: ligne.enrollment_id,
              eleve: ligne.student.id,
              nom: ligne.student.display_name,
              photo: photos.get(ligne.student.id),
              detail: ligne.student.matricule,
              statut: retenue?.status ?? null,
              erreur:
                retenue && !minutesValides(retenue) ? MINUTES_INVALIDES : undefined,
              complement:
                retenue && (retenue.status !== "present" || retenue.note) ? (
                  <Precisions
                    id={ligne.enrollment_id}
                    nom={ligne.student.display_name}
                    saisie={retenue}
                    surSaisie={(changement) =>
                      saisir(ligne.enrollment_id, changement)
                    }
                  />
                ) : undefined,
            }))}
            surChoix={(id, status) =>
              saisir(id, {
                status,
                ...(status === "late" ? {} : { minutes: "" }),
              })
            }
          />
          {partis > 0 ? (
            <p className="text-small text-texte-2">
              {pluriel(partis, "élève a quitté", "élèves ont quitté")} la classe
              depuis cet appel ; {partis > 1 ? "leur" : "sa"} présence reste
              enregistrée.
            </p>
          ) : null}
        </div>
      ) : (
        <Consultation feuille={feuille} />
      )}

      {saisissable && feuille.records.length > 0 ? (
        <BarreActions
          // Au téléphone, le registre se resserre au lieu de sortir de la barre.
          className="*:min-w-0"
          resume={
            <span className="flex w-86 max-w-full flex-col gap-1.5">
              <RegistreClasse
                cases={appelables.map(({ retenue }) => retenue?.status ?? null)}
              />
              <span className="font-medium text-texte-1">
                {[
                  resumer(bilan, manquants.length),
                  ouverte && modifiees.length === 0 && enregistreA
                    ? `Enregistré à ${formatTime(enregistreA)}`
                    : null,
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            </span>
          }
        >
          {ouverte ? (
            <>
              <Button
                variant="secondary"
                disabled={modifiees.length === 0 || valider.isPending}
                loading={enregistrer.isPending && dialogue === null}
                onClick={() => {
                  if (pretAEnvoyer()) envoyer().catch(() => undefined);
                }}
              >
                Enregistrer
              </Button>
              <Button
                loading={valider.isPending}
                loadingText="Validation…"
                disabled={enregistrer.isPending}
                onClick={() => {
                  if (manquants.length > 0) {
                    if (pretAEnvoyer()) setDialogue("restants");
                  } else {
                    void validerAppel(false);
                  }
                }}
              >
                Valider l&apos;appel
              </Button>
            </>
          ) : (
            <>
              <Button variant="secondary" onClick={abandonner}>
                Annuler
              </Button>
              <Button
                disabled={modifiees.length === 0}
                onClick={() => {
                  if (pretAEnvoyer()) setDialogue("motif");
                }}
              >
                Enregistrer la correction
              </Button>
            </>
          )}
        </BarreActions>
      ) : null}

      <ConfirmDialog
        open={dialogue === "restants"}
        onOpenChange={(ouvert) => setDialogue(ouvert ? "restants" : null)}
        title={`Noter ${pluriel(manquants.length, "élève présent", "élèves présents")} ?`}
        description={
          <p>
            {manquants.length === 1
              ? "Cet élève n'a pas encore de statut. Il sera noté présent et l'appel sera validé."
              : "Ces élèves n'ont pas encore de statut. Ils seront notés présents et l'appel sera validé."}{" "}
            Les parents des absents non justifiés sont alors prévenus.
          </p>
        }
        cancelLabel="Revenir à l'appel"
        confirmLabel="Noter présents et valider"
        loading={enCours}
        loadingLabel="Validation…"
        onConfirm={() => void validerAppel(true)}
      />
      <ConfirmDialog
        open={dialogue === "verrou"}
        onOpenChange={(ouvert) => {
          setDialogue(ouvert ? "verrou" : null);
          verrouiller.reset();
        }}
        title="Verrouiller cette feuille ?"
        description={
          <p>
            Plus personne ne pourra la corriger, même la direction, et un
            justificatif accepté ne la modifiera plus.
          </p>
        }
        confirmLabel="Verrouiller la feuille"
        loading={verrouiller.isPending}
        loadingLabel="Verrouillage…"
        error={verrouiller.error?.message}
        onConfirm={() => verrouiller.mutate()}
      />
      <Sheet
        open={dialogue === "motif"}
        onOpenChange={(ouvert) => setDialogue(ouvert ? "motif" : null)}
      >
        <SheetContent
          titre="Motif de la correction"
          description={`${pluriel(modifiees.length, "statut modifié", "statuts modifiés")}. L'ancienne valeur, la nouvelle et le motif sont conservés.`}
        >
          <FormulaireMotif
            surAnnulation={() => setDialogue(null)}
            surEnvoi={async (motif) => {
              try {
                await envoyer(motif);
                setCorrection(false);
                setDialogue(null);
              } catch (erreur) {
                if (
                  erreur instanceof ErreurApi &&
                  erreur.code === "VERSION_CONFLICT"
                ) {
                  setDialogue(null);
                  return;
                }
                throw erreur;
              }
            }}
          />
        </SheetContent>
      </Sheet>
    </>
  );
}

/** Motif, minutes et remarque, sous le nom d'un élève signalé. */
function Precisions({
  id,
  nom,
  saisie,
  surSaisie,
}: {
  id: string;
  nom: string;
  saisie: Saisie;
  surSaisie: (changement: Partial<Saisie>) => void;
}) {
  const absent =
    saisie.status === "absent" || saisie.status === "absent_justified";
  return (
    <div className="flex max-w-xl flex-wrap items-center gap-x-4 gap-y-2">
      {absent ? (
        <span className="inline-flex min-h-10 items-center gap-2 text-small">
          <Checkbox
            id={`justifiee-${id}`}
            aria-label={`Absence justifiée de ${nom}`}
            checked={saisie.status === "absent_justified"}
            onCheckedChange={(coche) =>
              surSaisie({
                status: coche === true ? "absent_justified" : "absent",
              })
            }
          />
          <label htmlFor={`justifiee-${id}`} className="cursor-pointer">
            Justifiée
          </label>
        </span>
      ) : null}
      {saisie.status === "late" ? (
        <span className="inline-flex items-center gap-1.5 text-small text-texte-2">
          <Input
            id={idMinutes(id)}
            type="text"
            inputMode="numeric"
            autoComplete="off"
            aria-label={`Minutes de retard de ${nom}`}
            aria-invalid={minutesValides(saisie) ? undefined : true}
            value={saisie.minutes}
            onChange={(evenement) => surSaisie({ minutes: evenement.target.value })}
            className="w-16 text-right tabular"
          />
          min
        </span>
      ) : null}
      <Input
        type="text"
        autoComplete="off"
        aria-label={`Remarque sur ${nom}`}
        placeholder="Remarque (facultatif)"
        maxLength={500}
        value={saisie.note}
        onChange={(evenement) => surSaisie({ note: evenement.target.value })}
        className="min-w-40 flex-1"
      />
    </div>
  );
}

/** Feuille en lecture : les exceptions ressortent, l'état normal reste neutre. */
function Consultation({ feuille }: { feuille: Feuille }) {
  return (
    <>
      <RegistreClasse
        haut
        cases={feuille.records.map(({ status }) => status)}
        className="max-w-3xl"
      />
      <TableauPresences feuille={feuille} />
    </>
  );
}

function TableauPresences({ feuille }: { feuille: Feuille }) {
  const photos = usePhotosDeClasse(feuille.class.id);
  return (
    <Tableau
      legende={`Présences de ${feuille.class.display_name}`}
      lignes={feuille.records}
      cle={(ligne) => ligne.enrollment_id}
      href={(ligne) => `/scolarite/presences/eleves/${ligne.student.id}`}
      colonnes={[
        {
          cle: "eleve",
          titre: "Élève",
          rendu: (ligne) => (
            <span className="flex items-center gap-3">
              <PhotoEleve
                id={ligne.student.id}
                nom={ligne.student.display_name}
                version={photos.get(ligne.student.id)}
                taille="sm"
              />
              <span className="min-w-0">{ligne.student.display_name}</span>
            </span>
          ),
        },
        {
          cle: "statut",
          titre: "Statut",
          mobile: "valeur",
          rendu: ({ status, minutes_late }) =>
            status ? (
              <Statut ton={STATUTS[status].ton} icone={STATUTS[status].icone}>
                {decrireStatut(status, minutes_late)}
              </Statut>
            ) : (
              <span className="text-texte-3">Sans statut</span>
            ),
        },
        {
          cle: "note",
          titre: "Remarque",
          mobile: "precision",
          rendu: (ligne) => ligne.note ?? "—",
        },
        {
          cle: "auteur",
          titre: "Saisi par",
          mobile: "precision",
          rendu: (ligne) =>
            ligne.recorded_by && ligne.recorded_at
              ? `${ligne.recorded_by.label}, ${formatDateHeure(ligne.recorded_at)}`
              : "",
        },
      ]}
    />
  );
}

/** Deux saisies différentes du même élève : l'utilisateur tranche. */
function PanneauConflits({
  ref,
  conflits,
  lignes,
  saisies,
  occupe,
  surServeur,
  surSaisie,
}: {
  ref: React.Ref<HTMLDivElement>;
  conflits: readonly Conflit[];
  lignes: readonly LigneFeuille[];
  saisies: Saisies;
  /** Un choix s'enregistre. */
  occupe: boolean;
  surServeur: (id: string) => void;
  surSaisie: (id: string) => void;
}) {
  return (
    <div
      ref={ref}
      role="alert"
      tabIndex={-1}
      className="flex flex-col gap-3 rounded-md bg-alerte-fond px-4 py-3 text-small"
    >
      <div className="flex flex-col gap-1">
        <p className="font-semibold text-texte-1">
          {conflits.length > 1
            ? "Ces élèves ont été notés autrement pendant votre saisie."
            : "Cet élève a été noté autrement pendant votre saisie."}
        </p>
        <p className="text-texte-2">
          Choisissez la valeur à garder, puis enregistrez à nouveau. Vos autres
          saisies sont conservées.
        </p>
      </div>
      <ul className="flex flex-col gap-3">
        {conflits.map((conflit) => {
          const id = conflit.enrollment_id;
          const nom =
            lignes.find((ligne) => ligne.enrollment_id === id)?.student
              .display_name ?? "Élève";
          const mienne = saisies[id];
          const serveur = decrireStatut(conflit.status, conflit.minutes_late);
          return (
            <li key={id} className="flex flex-wrap items-center gap-x-4 gap-y-2">
              <span className="min-w-0 flex-1 basis-60 text-texte-1">
                <span className="font-medium">{nom}</span> : {serveur}
                {conflit.updated_by ? `, par ${conflit.updated_by.label}` : ""} le{" "}
                {formatDateHeure(conflit.updated_at)}
              </span>
              <span className="flex flex-wrap gap-2">
                <Button
                  variant="secondary"
                  disabled={occupe}
                  onClick={() => surServeur(id)}
                >
                  Garder « {serveur} »
                </Button>
                {mienne ? (
                  <Button
                    variant="secondary"
                    disabled={occupe}
                    onClick={() => surSaisie(id)}
                  >
                    Garder ma saisie « {STATUTS[mienne.status].libelle} »
                  </Button>
                ) : null}
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

const schemaMotif = z.object({
  reason: texteRequis("Indiquez le motif de la correction.", 500).refine(
    (motif) => motif.length >= 3,
    "Précisez le motif en quelques mots.",
  ),
});

function FormulaireMotif({
  surEnvoi,
  surAnnulation,
}: {
  surEnvoi: (motif: string) => Promise<void>;
  surAnnulation: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaMotif,
    valeurs: { reason: "" },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={({ reason }) => surEnvoi(reason)}
    >
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        aide="Par exemple : arrivé après l'appel, erreur de saisie."
        lignes={3}
        maxLength={500}
      />
      <ActionsFormulaire
        libelle="Enregistrer la correction"
        surAnnulation={surAnnulation}
      />
    </Formulaire>
  );
}
