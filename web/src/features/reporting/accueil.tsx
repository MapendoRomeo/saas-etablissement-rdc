"use client";

/**
 * Accueil de l'établissement (US-17-01, UX-DASH-01), adapté à chacun : sa
 * journée pour l'enseignant, ce qui attend une décision pour la direction,
 * l'argent du jour pour le comptable. Le contenu vient de l'API, qui n'envoie
 * que ce que l'utilisateur a le droit de voir.
 */

import Link from "next/link";
import { Plus } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { ATraiter } from "@/features/reporting/a-traiter";
import { dessinerAccueil } from "@/features/reporting/affichage";
import { CaisseJour } from "@/features/reporting/caisse-jour";
import { ChiffresAccueil } from "@/features/reporting/chiffres-accueil";
import { GraphiqueRapport } from "@/features/reporting/graphique-rapport";
import { JourneeEnseignant } from "@/features/reporting/journee-enseignant";
import { lienSur } from "@/features/reporting/liens";
import { Salutation } from "@/features/reporting/salutation";
import type { DonneesAccueil, Indicateur } from "@/features/reporting/types";
import { ConfigurationATerminer } from "@/features/tenant/configuration-a-terminer";
import { useLecture } from "@/lib/api/requetes";
import { formatLongDate, formatTime } from "@/lib/format";
import { SiPermission, useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

/**
 * Appels déjà validés aujourd'hui, lus dans la précision du chiffre de présence
 * (« 2 appels validés »). Un autre jour ou un autre texte : on n'en montre pas.
 */
function appelsValides(indicateurs: readonly Indicateur[]): number {
  const presence = indicateurs.find(({ code }) => code === "attendance");
  if (presence?.period !== "Aujourd'hui") return 0;
  const texte = presence.details.find((detail) =>
    /^\d+ appels? validés?$/.test(detail),
  );
  return texte ? Number.parseInt(texte, 10) : 0;
}

function SansAnnee() {
  const { peut } = usePermissions();
  const configurable = peut("academic.year.manage");
  const lien = lienSur("/configuration/annees");
  return (
    <EmptyState
      title="Aucune année scolaire n'est active."
      description={
        configurable
          ? "Créez l'année et activez-la : classes, inscriptions et frais s'y rattachent."
          : "Cette page se remplira dès que la direction aura activé une année."
      }
      action={
        configurable && lien ? (
          <Button asChild>
            <Link href={lien}>Préparer l&apos;année scolaire</Link>
          </Button>
        ) : undefined
      }
    />
  );
}

/** La composition de l'accueil, en attente : rien ne saute à l'arrivée. */
function SqueletteAccueil() {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-busy="true"
      className="differe flex flex-col gap-10"
    >
      <span className="sr-only">Chargement de la vue d&apos;ensemble…</span>
      <div
        aria-hidden="true"
        className="grid gap-x-10 gap-y-4 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]"
      >
        <div className="h-60 rounded-xl bg-survol" />
        <div className="flex flex-col justify-around gap-4">
          {["w-3/5", "w-2/3", "w-1/2", "w-3/5"].map((largeur, rang) => (
            <div key={rang} className="flex items-center gap-3.5">
              <div className="size-9 rounded-md bg-survol" />
              <div className={cn("h-3.5 rounded-full bg-survol", largeur)} />
            </div>
          ))}
        </div>
      </div>
      <div
        aria-hidden="true"
        className="grid gap-3 md:grid-cols-2 xl:grid-cols-4"
      >
        {Array.from({ length: 4 }, (_, rang) => (
          <div key={rang} className="h-56 rounded-xl bg-survol" />
        ))}
      </div>
    </div>
  );
}

/** Compte sans fonction particulière, ou famille : dire où aller. */
function SansContenu({ vue }: { vue: DonneesAccueil["view"] }) {
  const famille = lienSur("/famille");
  if (vue === "family") {
    return (
      <EmptyState
        title="Vos informations sont dans l'espace famille."
        description="Notes, bulletins, absences et frais y sont réunis."
        action={
          famille ? (
            <Button asChild>
              <Link href={famille}>Ouvrir l&apos;espace famille</Link>
            </Button>
          ) : undefined
        }
      />
    );
  }
  return (
    <EmptyState
      title="Votre compte n'a pas encore de tâche ici."
      description="Le menu ouvre les écrans auxquels votre rôle donne accès. Si l'un d'eux vous manque, demandez-le à la direction."
    />
  );
}

function Contenu({ accueil }: { accueil: DonneesAccueil }) {
  const { view: vue, day, cash } = accueil;
  if (vue === "family" || vue === "basic") return <SansContenu vue={vue} />;
  const dessin = accueil.chart
    ? dessinerAccueil(accueil.chart, accueil.today)
    : null;
  const journee = day ? <JourneeEnseignant journee={day} /> : null;
  // L'enseignant lit déjà ses notes manquantes dans sa journée.
  const actions =
    vue === "teacher"
      ? accueil.actions.filter(({ code }) => code !== "marks_missing")
      : accueil.actions;
  return (
    <div className="flex flex-col gap-10">
      {vue === "teacher" ? journee : null}
      <ATraiter
        actions={actions}
        appelsValides={
          vue === "teacher" ? null : appelsValides(accueil.indicators)
        }
      />
      <ChiffresAccueil indicateurs={accueil.indicators} />
      {cash ? <CaisseJour caisse={cash} /> : null}
      {dessin ? <GraphiqueRapport dessin={dessin} /> : null}
      {/* Un directeur ou un préfet peut aussi enseigner. */}
      {vue !== "teacher" && day && day.classes.length > 0 ? journee : null}
    </div>
  );
}

/** Le geste le plus fréquent du comptable, à portée dès l'ouverture. */
function Encaisser() {
  const lien = lienSur("/finances/paiements/nouveau");
  if (!lien) return null;
  return (
    <SiPermission code="payment.create">
      <Button asChild>
        <Link href={lien}>
          <Plus aria-hidden="true" className="size-4.5" />
          Encaisser un paiement
        </Link>
      </Button>
    </SiPermission>
  );
}

export function Accueil() {
  const { annee, estCourante, lectureSeule } = useAnnee();
  const lecture = useLecture<DonneesAccueil>("/reports/dashboard", {
    parametres: { year_id: estCourante ? undefined : annee?.id },
  });
  const accueil = lecture.data;
  const sansAnnee = lecture.error?.code === "NO_ACTIVE_YEAR";
  return (
    <CorpsPage largeur="fiche" className="gap-9">
      <Salutation
        titre={accueil?.view === "teacher" ? "Ma journée" : "Vue d'ensemble"}
        accueil={accueil}
        contexte={
          accueil
            ? [
                formatLongDate(accueil.today),
                `Année ${accueil.year.name}`,
                accueil.period?.name,
                accueil.view === "family" || accueil.view === "basic"
                  ? null
                  : `Mis à jour à ${formatTime(accueil.generated_at)}`,
              ]
            : []
        }
        actions={
          accueil?.view === "finance" && !lectureSeule ? (
            <Encaisser />
          ) : undefined
        }
      />
      {sansAnnee && !accueil ? (
        <SansAnnee />
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La vue d'ensemble n'a pas pu être chargée."
          chargement={
            <SqueletteAccueil />
          }
        >
          {(donnees) => <Contenu accueil={donnees} />}
        </EtatLecture>
      )}
      <ConfigurationATerminer />
    </CorpsPage>
  );
}

