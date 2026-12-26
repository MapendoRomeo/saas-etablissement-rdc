"use client";

/**
 * Journée de l'enseignant : ses cours en frise, à la couleur de leur matière et
 * à la longueur de leur durée, puis ses notes à compléter et ses classes.
 */

import * as React from "react";
import Link from "next/link";
import {
  CircleCheck,
  CircleDashed,
  Clock,
  type LucideIcon,
} from "lucide-react";
import {
  APLATS,
  aplatMatiere,
  type Aplat,
} from "@/components/patterns/aplats";
import { EmptyState } from "@/components/patterns/empty-state";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { SectionPage } from "@/components/patterns/page";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { lienAppelDuCours } from "@/features/attendance/liens";
import { pluriel } from "@/features/reporting/affichage";
import { lienSur } from "@/features/reporting/liens";
import type { EtatAppel, Journee } from "@/features/reporting/types";
import { formatTime } from "@/lib/format";
import { useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

const APPELS: Record<
  EtatAppel,
  { mot: string; icone: LucideIcon; ton: StatusTone }
> = {
  done: { mot: "Appel validé", icone: CircleCheck, ton: "success" },
  open: { mot: "Appel à valider", icone: Clock, ton: "warning" },
  missing: { mot: "Appel à faire", icone: CircleDashed, ton: "neutral" },
};

function StatutAppel({ etat }: { etat: EtatAppel }) {
  const { mot, icone, ton } = APPELS[etat];
  return (
    <span className="flex">
      <Statut ton={ton} icone={icone}>
        {mot}
      </Statut>
    </span>
  );
}

/* Le cours du moment garde sa matière, mais à l'encre pleine. */
const APLATS_PLEINS: Record<Aplat, string> = {
  menthe: "bg-encre-menthe text-menthe",
  ciel: "bg-encre-ciel text-ciel",
  lilas: "bg-encre-lilas text-lilas",
  rose: "bg-encre-rose text-rose",
  beurre: "bg-encre-beurre text-beurre",
  peche: "bg-encre-peche text-peche",
  sauge: "bg-encre-sauge text-sauge",
  brume: "bg-encre-brume text-brume",
};

/** « 07:24 » à Kinshasa, relue toutes les trente secondes. */
function useHeure(): string {
  const [heure, setHeure] = React.useState(() => formatTime(new Date()));
  React.useEffect(() => {
    const minuterie = setInterval(
      () => setHeure(formatTime(new Date())),
      30_000,
    );
    return () => clearInterval(minuterie);
  }, []);
  return heure;
}

const minutes = (heure: string) =>
  Number(heure.slice(0, 2)) * 60 + Number(heure.slice(3, 5));

type Cours = Journee["courses"][number];

function BlocCours({
  seance,
  repere,
}: {
  seance: Cours;
  /** « En cours », ou « À suivre » tant qu'aucun cours n'a lieu. */
  repere: string | null;
}) {
  const aplat = aplatMatiere(seance.subject);
  const lien = lienSur(lienAppelDuCours(seance.class.id, seance.slot_id));
  const { mot, icone: Icone } = APPELS[seance.attendance];
  const duree = minutes(seance.end_time) - minutes(seance.start_time);
  const cours = (
    <>
      <span className="text-small font-medium tabular">
        {seance.start_time} – {seance.end_time}
      </span>
      <span className="sr-only"> · </span>
      <span
        className={cn(
          "font-semibold break-words",
          repere ? "text-title" : "text-headline",
        )}
      >
        {seance.subject}
      </span>
    </>
  );
  return (
    <li
      style={{ flexGrow: Math.max(30, duree) * (repere ? 1.5 : 1) }}
      className={cn(
        "relative flex min-w-0 flex-col gap-1 rounded-xl p-4 lg:min-h-48 lg:min-w-42 lg:basis-0 lg:p-5",
        "has-focus-visible:outline-3 has-focus-visible:-outline-offset-4 has-focus-visible:outline-current",
        repere ? APLATS_PLEINS[aplat] : APLATS[aplat],
      )}
    >
      {lien ? (
        <Link
          href={lien}
          className="flex flex-col gap-1 outline-none after:absolute after:inset-0 after:rounded-xl"
        >
          {cours}
        </Link>
      ) : (
        <span className="flex flex-col gap-1">{cours}</span>
      )}
      <p className="text-small text-balance">
        {seance.class.display_name}
        {seance.room ? (
          <>
            {/* Dans un bloc étroit de la frise, la salle a sa propre ligne. */}
            <span className="lg:sr-only"> · </span>
            <span className="lg:block">{seance.room}</span>
          </>
        ) : null}
      </p>
      {seance.replaces ? (
        <p className="text-small">Remplace {seance.replaces}</p>
      ) : null}
      <span className="mt-auto inline-flex items-center gap-1.5 pt-2 text-caption font-semibold max-lg:absolute max-lg:top-4 max-lg:right-4 max-lg:pt-0">
        <Icone aria-hidden="true" strokeWidth={2} className="size-4 shrink-0" />
        {mot}
      </span>
      {repere ? (
        <span className="mt-1 inline-flex h-6 items-center self-start rounded-full bg-fond px-2.5 text-micro font-semibold text-texte-1 lg:absolute lg:top-4 lg:right-4 lg:mt-0">
          {repere}
        </span>
      ) : null}
    </li>
  );
}

function CoursDuJour({ cours }: { cours: readonly Cours[] }) {
  const heure = useHeure();
  const enCours = cours.findIndex(
    ({ start_time, end_time }) => start_time <= heure && heure < end_time,
  );
  const vise =
    enCours >= 0
      ? enCours
      : cours.findIndex(({ start_time }) => start_time > heure);
  return (
    <SectionPage titre="Cours du jour">
      {cours.length === 0 ? (
        <p className="text-small text-texte-2">
          Aucun cours aujourd&apos;hui dans l&apos;emploi du temps publié.
        </p>
      ) : (
        <ul className="flex flex-col gap-2 lg:flex-row lg:overflow-x-auto">
          {cours.map((seance, rang) => {
            const precedent = cours[rang - 1];
            const pause = precedent
              ? minutes(seance.start_time) - minutes(precedent.end_time)
              : 0;
            return (
              <React.Fragment key={`${seance.slot_id}-${seance.class.id}`}>
                {pause > 0 ? (
                  // Rien à cette heure-là : la page du cahier reste blanche.
                  <li
                    aria-hidden="true"
                    style={{ flexGrow: Math.min(45, pause) }}
                    className="seyes rounded-lg max-lg:hidden lg:basis-0"
                  />
                ) : null}
                <BlocCours
                  seance={seance}
                  repere={
                    rang === vise ? (enCours >= 0 ? "En cours" : "À suivre") : null
                  }
                />
              </React.Fragment>
            );
          })}
        </ul>
      )}
    </SectionPage>
  );
}

export function JourneeEnseignant({ journee }: { journee: Journee }) {
  const { courses: cours, classes, evaluations } = journee;
  const { profiles } = useSession();
  if (classes.length === 0) {
    // Rien confié, ou tout assuré par un remplaçant : « Mon service » dit lequel des deux.
    return (
      <EmptyState
        title="Aucune classe n'est à votre charge aujourd'hui."
        description="Vos cours et vos appels apparaissent ici dès que la direction vous en confie, ou à la fin d'un remplacement."
        action={
          profiles.teacher_id ? (
            <Button asChild variant="secondary">
              <Link href="/compte/service">Voir mon service</Link>
            </Button>
          ) : undefined
        }
      />
    );
  }
  const reste = journee.evaluations_total - evaluations.length;
  return (
    <div className="flex flex-col gap-10">
      <CoursDuJour cours={cours} />
      <div className="grid gap-x-14 gap-y-9 lg:grid-cols-2">
        {evaluations.length > 0 ? (
          <ListeGroupee
            titre="Notes à compléter"
            aide={
              reste > 0
                ? `${pluriel(reste, "autre évaluation est incomplète", "autres évaluations sont incomplètes")}.`
                : undefined
            }
          >
            {evaluations.map((evaluation) => (
              <LigneListe
                key={evaluation.id}
                titre={evaluation.title}
                detail={`${evaluation.subject} · ${evaluation.class}`}
                valeur={pluriel(
                  evaluation.missing,
                  "note manquante",
                  "notes manquantes",
                )}
                href={lienSur(evaluation.href)}
              />
            ))}
          </ListeGroupee>
        ) : null}
        <ListeGroupee titre="Mes classes">
          {classes.map((ligne) => (
            <LigneListe
              key={ligne.class.id}
              titre={ligne.class.display_name}
              detail={[
                pluriel(ligne.student_count, "élève", "élèves"),
                ligne.is_homeroom ? "vous êtes titulaire" : null,
              ]
                .filter(Boolean)
                .join(" · ")}
              // L'appel de la journée revient au titulaire ; les autres le font
              // cours par cours, dans la frise ci-dessus.
              valeur={
                ligne.is_homeroom || ligne.attendance !== "missing" ? (
                  <StatutAppel etat={ligne.attendance} />
                ) : undefined
              }
              href={lienSur(`/scolarite/classes/${ligne.class.id}`)}
            />
          ))}
        </ListeGroupee>
      </div>
    </div>
  );
}
