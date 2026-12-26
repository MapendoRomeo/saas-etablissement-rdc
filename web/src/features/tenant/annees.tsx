"use client";

import Link from "next/link";
import { CalendarDays, CalendarX2, LockOpen } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Onglets } from "@/components/patterns/onglets";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import {
  DialogueMotif,
  type DemandeMotif,
} from "@/features/tenant/dialogue-motif";
import { Frise } from "@/features/tenant/frise";
import {
  STATUTS_ANNEE,
  dateCourte,
  intervalleLong,
} from "@/features/tenant/libelles";
import {
  LECTURES_CALENDRIER,
  TableauPeriodes,
} from "@/features/tenant/periodes";
import type { Annee, Periode } from "@/features/tenant/types";
import { useDialogue } from "@/features/tenant/use-dialogue";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const CHEMIN = "/academics/years";
const NOUVELLE = "/configuration/annees/nouvelle";

/** L'année en cours, puis celles en préparation, puis les plus récentes. */
function ordonner(annees: readonly Annee[]): Annee[] {
  const rang = (annee: Annee) =>
    annee.status === "active" ? 0 : annee.status === "planned" ? 1 : 2;
  return [...annees].sort(
    (a, b) =>
      rang(a) - rang(b) ||
      (rang(a) === 1
        ? a.start_date.localeCompare(b.start_date)
        : b.start_date.localeCompare(a.start_date)),
  );
}

/** La période où se saisissent les notes, au découpage le plus fin. */
function periodeOuverte(annees: readonly Annee[]): Periode | undefined {
  const periodes = annees.find((a) => a.status === "active")?.periods ?? [];
  const ouvertes = periodes.filter((p) => p.status === "open");
  return ouvertes.find((p) => p.parent_period_id !== null) ?? ouvertes[0];
}

export function EcranAnnees() {
  const { peut } = usePermissions();
  const gerable = peut("academic.year.manage");
  const lecture = useLecture<{ items: Annee[] }>(CHEMIN);
  const annees = ordonner(lecture.data?.items ?? []);
  const ouverte = periodeOuverte(annees);
  return (
    <CorpsPage>
      <EntetePage
        titre="Années scolaires"
        precision={ouverte ? `${ouverte.name} en cours` : undefined}
        actions={
          gerable && annees.length > 0 ? (
            <Button asChild variant="secondary">
              <Link href={NOUVELLE}>Préparer une année</Link>
            </Button>
          ) : null
        }
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="Les années scolaires n'ont pas pu être chargées."
        chargement={
          <SkeletonTable rows={6} label="Chargement des années scolaires…" />
        }
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            icon={CalendarDays}
            title="Aucune année scolaire n'est définie."
            description="Classes, notes, présences et frais se rattachent à une année."
            action={
              gerable ? (
                <Button asChild>
                  <Link href={NOUVELLE}>Créer la première année</Link>
                </Button>
              ) : undefined
            }
          />
        }
      >
        {() =>
          annees.length === 1 && annees[0] ? (
            <FicheAnnee id={annees[0].id} gerable={gerable} annees={annees} />
          ) : (
            <Onglets
              libelle="Années scolaires"
              parametre="voir"
              onglets={annees.map((annee) => ({
                cle: annee.id,
                libelle: annee.name,
                contenu: (
                  <FicheAnnee id={annee.id} gerable={gerable} annees={annees} />
                ),
              }))}
            />
          )
        }
      </EtatLecture>
    </CorpsPage>
  );
}

/** Des jours hors de toute période : normal en vacances, sinon à corriger. */
function Trous({ annee }: { annee: Annee }) {
  const trous = annee.gaps ?? [];
  if (trous.length === 0) return null;
  return (
    <Alerte ton="attention" titre="Des jours ne sont dans aucune période.">
      <ul className="flex flex-col gap-0.5">
        {trous.map((trou) => (
          <li key={trou.start_date + trou.after}>
            {trou.start_date === trou.end_date
              ? `Le ${dateCourte(trou.start_date)}`
              : `Du ${dateCourte(trou.start_date)} au ${dateCourte(trou.end_date)}`}
            , entre « {trou.after} » et « {trou.before} ».
          </li>
        ))}
      </ul>
      <p>
        C&apos;est normal pour des vacances. Sinon, modifiez le calendrier : une
        évaluation de ces jours-là ne compterait nulle part.
      </p>
    </Alerte>
  );
}

type TransitionAnnee = {
  annee: Annee;
  etape: "activate" | "close" | "reopen";
  reason?: string;
};

const SUCCES: Record<TransitionAnnee["etape"], (nom: string) => string> = {
  activate: (nom) => `L'année ${nom} est active.`,
  close: (nom) => `L'année ${nom} est clôturée.`,
  reopen: (nom) => `L'année ${nom} est rouverte.`,
};

function FicheAnnee({
  id,
  gerable,
  annees,
}: {
  id: string;
  gerable: boolean;
  annees: readonly Annee[];
}) {
  const lecture = useLecture<Annee>(`${CHEMIN}/${id}`);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Le calendrier n'a pas pu être chargé."
      chargement={<SkeletonTable rows={6} label="Chargement du calendrier…" />}
    >
      {(annee) => (
        <Calendrier annee={annee} gerable={gerable} annees={annees} />
      )}
    </EtatLecture>
  );
}

function Calendrier({
  annee,
  gerable,
  annees,
}: {
  annee: Annee;
  gerable: boolean;
  annees: readonly Annee[];
}) {
  const confirmation = useDialogue<"activate" | "close">();
  const demande = useDialogue<DemandeMotif>();
  const transition = useEcriture<TransitionAnnee, Annee>({
    chemin: (v) => `${CHEMIN}/${v.annee.id}/${v.etape}`,
    corps: ({ reason }) => (reason ? { reason } : undefined),
    invalide: LECTURES_CALENDRIER,
    succes: (reponse, v) => SUCCES[v.etape](reponse.name),
    apresSucces: confirmation.fermer,
  });
  const modifiable = annee.status === "active" || annee.status === "planned";
  const autreActive = annees.find(
    (autre) => autre.status === "active" && autre.id !== annee.id,
  );
  const lienCalendrier = `/configuration/annees/${annee.id}`;
  const cloture = confirmation.objet === "close";

  function demander(suite: "activate" | "close") {
    transition.reset();
    confirmation.ouvrir(suite);
  }

  const actions = gerable ? (
    <>
      {modifiable ? (
        <Button asChild variant="secondary">
          <Link href={lienCalendrier}>Modifier le calendrier</Link>
        </Button>
      ) : null}
      {annee.status === "planned" && !autreActive ? (
        <Button onClick={() => demander("activate")}>Activer l&apos;année</Button>
      ) : null}
      <MenuActions
        contour
        libelle={`Actions pour l'année ${annee.name}`}
        actions={[
          annee.status === "active" && {
            libelle: "Clôturer l'année",
            icone: CalendarX2,
            destructive: true,
            surChoix: () => demander("close"),
          },
          annee.status === "closed" && {
            libelle: "Rouvrir l'année",
            icone: LockOpen,
            surChoix: () =>
              demande.ouvrir({
                titre: `Rouvrir l'année ${annee.name} ?`,
                consequence:
                  "Elle redevient l'année en cours. Aucune autre année ne doit être active.",
                action: "Rouvrir l'année",
                confirmer: (reason) =>
                  transition.mutateAsync({ annee, etape: "reopen", reason }),
              }),
          },
        ]}
      />
    </>
  ) : null;

  return (
    <SectionPage
      titre={annee.name}
      aide={`${STATUTS_ANNEE[annee.status]} · ${intervalleLong(annee.start_date, annee.end_date)}`}
      actions={actions}
      className="gap-5"
    >
      {annee.status === "planned" && autreActive ? (
        <p className="text-small text-texte-2">
          Vous pourrez l&apos;activer une fois l&apos;année {autreActive.name}{" "}
          clôturée.
        </p>
      ) : null}
      {annee.periods.length === 0 ? (
        <EmptyState
          icon={CalendarDays}
          title="Cette année n'a pas encore de période."
          description="Les notes et les bulletins se rattachent aux périodes."
          action={
            gerable && modifiable ? (
              <Button asChild variant="secondary">
                <Link href={lienCalendrier}>Définir les périodes</Link>
              </Button>
            ) : undefined
          }
        />
      ) : (
        <>
          {gerable && modifiable ? <Trous annee={annee} /> : null}
          <Frise annee={annee} />
          <TableauPeriodes annee={annee} gerable={gerable} />
        </>
      )}
      <ConfirmDialog
        open={confirmation.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) confirmation.fermer();
        }}
        title={
          cloture
            ? `Clôturer l'année ${annee.name} ?`
            : `Activer l'année ${annee.name} ?`
        }
        description={
          cloture
            ? "Ses notes, présences et périodes ne changeront plus. Elle reste consultable ; la rouvrir demandera un motif."
            : "Elle devient l'année en cours pour toute l'école : classes, présences, notes et frais s'y rattachent."
        }
        confirmLabel={cloture ? "Clôturer l'année" : "Activer l'année"}
        loadingLabel={cloture ? "Clôture…" : "Activation…"}
        variant={cloture ? "destructive" : "primary"}
        loading={transition.isPending}
        error={transition.error?.message}
        onConfirm={() => {
          if (confirmation.objet) {
            transition.mutate({ annee, etape: confirmation.objet });
          }
        }}
      />
      <DialogueMotif
        ouvert={demande.ouvert}
        demande={demande.objet}
        surFermeture={() => {
          demande.fermer();
          transition.reset();
        }}
      />
    </SectionPage>
  );
}
