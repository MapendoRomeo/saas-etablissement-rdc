"use client";

/** Absences et retards des appels validés par l'école (UX-PAR-03, US-21-09). */

import * as React from "react";
import {
  CalendarCheck,
  CircleCheck,
  CircleX,
  Clock,
  type LucideIcon,
} from "lucide-react";
import { APLATS } from "@/components/patterns/aplats";
import { Registre } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Button } from "@/components/ui/button";
import { nommerAbsences } from "@/features/attendance/libelles";
import { JustificatifsDeLEnfant } from "@/features/famille/justificatifs-enfant";
import {
  Ligne,
  SqueletteLignes,
  type TonLigne,
} from "@/features/famille/ligne";
import {
  FRAICHEUR,
  formatDateSimple,
  formatJour,
  formatPourcentage,
} from "@/features/famille/textes";
import type {
  Assiduite,
  Enfant,
  StatutPresence,
} from "@/features/famille/types";
import { useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

const STATUTS: Record<
  StatutPresence,
  { libelle: string; ton: TonLigne; icone: LucideIcon }
> = {
  absent: { libelle: "Absent", ton: "danger", icone: CircleX },
  absent_justified: { libelle: "Justifiée", ton: "info", icone: CircleCheck },
  late: { libelle: "Retard", ton: "alerte", icone: Clock },
};

const PREMIERS = 20;

type Evenement = Assiduite["records"][number];

function moment(evenement: Evenement): string | null {
  const demiJournee = { morning: "Matin", afternoon: "Après-midi" };
  const heure = evenement.start_time ?? evenement.slot_label;
  const morceaux = [
    evenement.half_day ? demiJournee[evenement.half_day] : null,
    heure,
    evenement.subject_name,
    evenement.minutes_late ? `${evenement.minutes_late} min de retard` : null,
  ].filter(Boolean);
  return morceaux.length > 0 ? morceaux.join(" · ") : null;
}

function Chiffre({ valeur, libelle }: { valeur: number; libelle: string }) {
  return (
    <div className="flex flex-col-reverse justify-end gap-0.5">
      <dt className="text-small text-texte-2">{libelle}</dt>
      <dd>
        <GrandChiffre className="text-texte-1">{valeur}</GrandChiffre>
      </dd>
    </div>
  );
}

function DetailAbsences({
  donnees,
  justifiable,
}: {
  donnees: Assiduite;
  /** Le justificatif se dépose plus bas, dans la même rubrique. */
  justifiable: boolean;
}) {
  const { summary, records, from } = donnees;
  const [tout, setTout] = React.useState(false);
  const affiches = tout ? records : records.slice(0, PREMIERS);
  const presences = summary.total - summary.absent - summary.justified;
  return (
    <div className="flex max-w-texte flex-col gap-7">
      <div className={cn("flex flex-col gap-4 rounded-xl p-5 md:p-7", APLATS.menthe)}>
        <p className="text-title font-semibold text-balance">
          {summary.rate
            ? `Présent à ${formatPourcentage(summary.rate)} des appels`
            : "Appels"}
          {from ? ` depuis le ${formatDateSimple(from)}` : null}.
        </p>
        {/* Une case par appel, comme au registre : hachurée, il manquait. */}
        <Registre
          fait={presences}
          total={summary.total}
          libelle={`Présent à ${presences} appels sur ${summary.total}`}
        />
      </div>
      <div className="flex flex-col gap-3">
        <dl className="grid grid-cols-3 gap-4">
          <Chiffre
            valeur={summary.absent}
            libelle={nommerAbsences(
              summary.absent,
              summary.absent_lessons,
              "à justifier",
            )}
          />
          <Chiffre
            valeur={summary.justified}
            libelle={nommerAbsences(
              summary.justified,
              summary.justified_lessons,
              "justifié",
            )}
          />
          <Chiffre
            valeur={summary.late}
            libelle={summary.late > 1 ? "retards" : "retard"}
          />
        </dl>
        {summary.absent > 0 && !justifiable ? (
          <p className="text-body text-texte-2">
            Pour justifier une absence, adressez-vous à l&apos;école.
          </p>
        ) : null}
        {records.some(({ counted }) => !counted) ? (
          <p className="text-body text-texte-2">
            Une journée ne compte qu&apos;une fois. Quand l&apos;école a fait
            l&apos;appel de la journée, les cours manqués ce jour-là se lisent
            dans la liste, sans s&apos;ajouter au total.
          </p>
        ) : null}
      </div>
      {records.length > 0 ? (
        <ul aria-label="Absences et retards">
          {affiches.map((evenement, index) => {
            const { libelle, ton, icone } = STATUTS[evenement.status];
            return (
              <Ligne
                key={`${evenement.date}-${index}`}
                icone={icone}
                ton={ton}
                titre={formatJour(evenement.date)}
                detail={moment(evenement)}
                valeur={libelle}
              />
            );
          })}
        </ul>
      ) : (
        <p className="text-body text-texte-2">Aucune absence, aucun retard.</p>
      )}
      {!tout && records.length > PREMIERS ? (
        <Button
          variant="secondary"
          size="lg"
          className="self-start"
          onClick={() => setTout(true)}
        >
          Afficher les {records.length - PREMIERS} plus anciennes
        </Button>
      ) : null}
    </div>
  );
}

export function AbsencesDeLEnfant({
  eleveId,
  enfant,
}: {
  eleveId: string;
  /** Absent tant que la liste des enfants se charge. */
  enfant: Enfant | undefined;
}) {
  const { peut, souscrit } = usePermissions();
  // Sans classe, il n'y a plus d'absence à justifier.
  const justificatifs =
    peut("attendance.read") && souscrit("attendance") && Boolean(enfant?.class);
  const parent = enfant?.relationship_type !== "self";
  const absences = useLecture<Assiduite>(
    `/family/children/${eleveId}/attendance`,
    { fraicheur: FRAICHEUR },
  );
  return (
    <div className="flex flex-col gap-9">
      <EtatLecture
        lecture={absences}
        titreErreur="Les absences n'ont pas pu être chargées."
        chargement={
          <SqueletteLignes lignes={5} libelle="Chargement des absences…" />
        }
        estVide={({ summary }) => summary.total === 0}
        vide={
          <EmptyState
            icon={CalendarCheck}
            title="Aucun appel n'est encore enregistré cette année."
            description="Les absences et les retards apparaîtront ici après l'appel."
          />
        }
      >
        {(donnees) => (
          <DetailAbsences
            donnees={donnees}
            justifiable={justificatifs && parent}
          />
        )}
      </EtatLecture>
      {/* Même sans aucun appel : une absence prévue se justifie avant d'avoir lieu. */}
      {justificatifs ? (
        <JustificatifsDeLEnfant
          eleveId={eleveId}
          depose={parent}
          jour={
            absences.data?.records.find(({ status }) => status === "absent")
              ?.date
          }
        />
      ) : null}
    </div>
  );
}
