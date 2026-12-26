"use client";

/**
 * Ce que l'on vient chercher sur une fiche avant de l'ouvrir en détail : est-il
 * là, est-il à jour de ses frais, où est-il attendu. Chaque repère suit le
 * droit de le lire ; celui que l'API refuse ou n'a pas disparaît.
 */

import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { CalendarCheck2, Clock, Wallet } from "lucide-react";
import { aplatMatiere } from "@/components/patterns/aplats";
import { Anneau, Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Tuile } from "@/components/patterns/tuile";
import {
  nommerAbsences,
  pluriel,
  taux,
} from "@/features/attendance/libelles";
import type { HistoriqueEleve } from "@/features/attendance/types";
import type { Eleve } from "@/features/eleves/types";
import type { TotauxDevise } from "@/features/finance/types";
import { useMaintenant } from "@/features/timetable/maintenant";
import {
  formatPlage,
  nomJour,
  prochainCours,
} from "@/features/timetable/semaine";
import type { VueClasse } from "@/features/timetable/types";
import { useLecture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";

type Solde = { currency_totals: TotauxDevise[] };

export function ReperesEleve({ eleve }: { eleve: Eleve }) {
  const { peut, souscrit } = usePermissions();
  const { annee } = useAnnee();
  const classe = eleve.current_enrollment?.class;
  const assiduite = useLecture<HistoriqueEleve>(
    classe && peut("attendance.read") && souscrit("attendance")
      ? `/attendance/students/${eleve.id}/history`
      : null,
  );
  const solde = useLecture<Solde>(
    annee && peut("invoice.read") && souscrit("finance")
      ? `/finance/balances/students/${eleve.id}`
      : null,
    { parametres: { year_id: annee?.id } },
  );
  const semaine = useLecture<VueClasse>(
    classe && peut("timetable.read") && souscrit("timetable")
      ? `/timetable/classes/${classe.id}`
      : null,
  );
  const reperes = [
    repere("assiduite", assiduite, (donnees) => (
      <Assiduite key="assiduite" eleve={eleve} bilan={donnees.summary} />
    )),
    repere("solde", solde, (donnees) => (
      <ResteAPayer
        key="solde"
        eleve={eleve}
        totaux={donnees.currency_totals}
      />
    )),
    repere("cours", semaine, (donnees) =>
      classe && donnees.entries.length > 0 ? (
        <ProchainCours key="cours" classe={classe.id} semaine={donnees} />
      ) : null,
    ),
  ].filter(Boolean);
  if (reperes.length === 0) return null;
  return (
    <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">{reperes}</div>
  );
}

/** Place tenue pendant la lecture, contenu ensuite, rien en cas de refus. */
function repere<T>(
  cle: string,
  lecture: UseQueryResult<T, unknown>,
  rendre: (donnees: T) => ReactNode,
): ReactNode {
  if (lecture.data !== undefined) return rendre(lecture.data);
  if (lecture.fetchStatus === "idle" || lecture.isError) return null;
  return (
    <div
      key={cle}
      aria-hidden="true"
      className="differe min-h-44 rounded-xl bg-structure"
    />
  );
}

function Assiduite({
  eleve,
  bilan,
}: {
  eleve: Eleve;
  bilan: HistoriqueEleve["summary"];
}) {
  const { rate, absent, justified, late, total } = bilan;
  const { absent_lessons, justified_lessons } = bilan;
  return (
    <Tuile
      aplat="menthe"
      titre="Assiduité"
      icone={CalendarCheck2}
      href={`/scolarite/presences/eleves/${eleve.id}`}
    >
      {rate === null ? (
        <p className="mt-auto text-headline font-semibold text-balance">
          Aucun appel validé pour l&apos;instant.
        </p>
      ) : (
        <div className="mt-auto flex items-center gap-4">
          <Anneau
            fait={Number(rate)}
            total={100}
            libelle={`${taux(rate)} d'assiduité`}
            className="size-26 shrink-0"
          >
            <span className="text-title font-semibold tabular">
              {taux(rate)}
            </span>
          </Anneau>
          <ul className="flex min-w-0 flex-col gap-1 text-small">
            <li className="font-semibold">
              {absent}{" "}
              {nommerAbsences(
                absent,
                absent_lessons,
                absent > 0 ? "non justifié" : "",
              )}
            </li>
            {justified > 0 ? (
              <li>
                {justified}{" "}
                {nommerAbsences(justified, justified_lessons, "justifié")}
              </li>
            ) : null}
            <li>{pluriel(late, "retard", "retards")}</li>
            <li className="text-caption">
              sur {pluriel(total, "appel validé", "appels validés")}
            </li>
          </ul>
        </div>
      )}
    </Tuile>
  );
}

function ResteAPayer({
  eleve,
  totaux,
}: {
  eleve: Eleve;
  totaux: readonly TotauxDevise[];
}) {
  return (
    <Tuile
      aplat="beurre"
      titre="Reste à payer"
      icone={Wallet}
      href={`/finances/factures?q=${encodeURIComponent(eleve.matricule)}`}
    >
      {totaux.length === 0 ? (
        <p className="mt-auto text-headline font-semibold text-balance">
          Aucune facture émise cette année.
        </p>
      ) : (
        <div className="mt-auto flex flex-col gap-4">
          {totaux.map((t) => {
            const du = t.invoiced_minor - (t.credited_minor ?? 0);
            const regle = `${formatMontant(t.paid_minor, t.currency)} réglés sur ${formatMontant(du, t.currency)}`;
            return (
              <div key={t.currency} className="flex flex-col gap-1.5">
                <GrandChiffre>
                  {formatMontant(t.balance_minor, t.currency)}
                </GrandChiffre>
                <Avancement
                  fait={t.paid_minor}
                  total={du}
                  libelle={regle}
                />
                <p className="text-caption">
                  {regle}
                  {t.overdue_minor > 0
                    ? `, dont ${formatMontant(t.overdue_minor, t.currency)} en retard`
                    : ""}
                </p>
              </div>
            );
          })}
        </div>
      )}
    </Tuile>
  );
}

function ProchainCours({
  classe,
  semaine,
}: {
  classe: string;
  semaine: VueClasse;
}) {
  const proche = prochainCours(semaine.entries, useMaintenant());
  if (!proche) return null;
  const { cours, moment } = proche;
  return (
    <Tuile
      aplat={aplatMatiere(cours.subject.name)}
      titre={moment === "en-cours" ? "Cours en ce moment" : "Prochain cours"}
      icone={Clock}
      href={`/scolarite/emploi-du-temps?vue=classe&id=${classe}`}
    >
      <div className="mt-auto flex flex-col gap-1">
        <p className="text-title font-semibold text-balance">
          {cours.subject.name}
        </p>
        <p className="text-small font-medium">
          {moment === "plus-tard"
            ? nomJour(cours.day_of_week)
            : "Aujourd'hui"}
          , {formatPlage(cours.start_time, cours.end_time)}
        </p>
        <p className="text-caption">
          {[cours.room?.name, cours.teacher.display_name]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </div>
    </Tuile>
  );
}
