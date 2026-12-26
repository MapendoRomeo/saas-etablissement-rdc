"use client";

/**
 * Accueil famille (UX-PAR-01) : ce qui demande une action d'abord, puis le
 * cahier de chaque enfant. Une seule requête pour tout l'écran, qui s'ouvre
 * souvent sur une connexion lente.
 */

import * as React from "react";
import Link from "next/link";
import {
  ArrowUpRight,
  Award,
  CalendarCheck,
  CalendarX,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  FileText,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { nommerAbsences } from "@/features/attendance/libelles";
import { Cahier, couperNom } from "@/features/famille/cahier";
import {
  LigneAction,
  SqueletteAplats,
  type LigneActionProps,
} from "@/features/famille/ligne";
import {
  FRAICHEUR,
  compter,
  formatPourcentage,
  formatRang,
  titreBulletin,
} from "@/features/famille/textes";
import type { Enfant } from "@/features/famille/types";
import { useLecture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

export type OngletEnfant =
  | "notes"
  | "bulletins"
  | "absences"
  | "horaires"
  | "paiements"
  | "documents";

export const lienEnfant = (id: string, onglet?: OngletEnfant) =>
  onglet && onglet !== "notes"
    ? `/famille/${id}?onglet=${onglet}`
    : `/famille/${id}`;

export function useEnfants() {
  return useLecture<{ items: Enfant[] }>("/family/children", {
    fraicheur: FRAICHEUR,
  });
}

type Action = LigneActionProps & { cle: string };

/** Bulletins à lire, puis absences, puis factures en retard. */
export function actionsAttendues(enfants: readonly Enfant[]): Action[] {
  const bulletins = enfants
    .filter(({ alerts }) => alerts.unread_report_cards > 0)
    .map(({ student, alerts }): Action => ({
      cle: `bulletin-${student.id}`,
      icone: FileText,
      ton: "info",
      titre:
        alerts.unread_report_cards > 1
          ? `${alerts.unread_report_cards} nouveaux bulletins à lire`
          : "Nouveau bulletin à lire",
      detail: student.display_name,
      href: lienEnfant(student.id, "bulletins"),
    }));
  const absences = enfants
    .filter(({ alerts }) => alerts.absences_30d > 0)
    .map(({ student, alerts }): Action => ({
      cle: `absence-${student.id}`,
      icone: CalendarX,
      ton: "alerte",
      titre: `${alerts.absences_30d} ${nommerAbsences(alerts.absences_30d, alerts.absent_lessons_30d, "non justifié")}`,
      detail: `${student.display_name} · 30\u00a0derniers\u00a0jours`,
      href: lienEnfant(student.id, "absences"),
    }));
  const factures = enfants
    .filter(({ alerts }) => (alerts.overdue_invoices ?? 0) > 0)
    .map(({ student, alerts, balances }): Action => ({
      cle: `facture-${student.id}`,
      icone: CircleAlert,
      ton: "danger",
      titre: `${(balances ?? [])
        .filter((solde) => solde.overdue_minor > 0)
        .map((solde) => formatMontant(solde.overdue_minor, solde.currency))
        .join(" et ")} en retard`,
      detail: `${student.display_name} · ${compter(alerts.overdue_invoices ?? 0, "facture")}`,
      href: lienEnfant(student.id, "paiements"),
    }));
  return [...bulletins, ...absences, ...factures];
}

/** Les absences justifiées ne sont pas comptées ici : « Aucune » serait faux. */
function resumeAbsences({
  absences_30d,
  absent_lessons_30d,
  late_30d,
}: Enfant["alerts"]): string {
  const morceaux = [
    absences_30d > 0
      ? `${absences_30d} ${nommerAbsences(absences_30d, absent_lessons_30d)}`
      : null,
    late_30d > 0 ? compter(late_30d, "retard") : null,
  ].filter(Boolean);
  return morceaux.length > 0 ? morceaux.join(", ") : "Rien à signaler";
}

/** Une rubrique et ce qu'elle dit aujourd'hui, en une phrase. */
function Fait({
  icone: Icone,
  rubrique,
  precision,
  href,
  children,
}: {
  icone: LucideIcon;
  rubrique: string;
  /** Sur quoi porte la phrase : une période. */
  precision?: string;
  href: string;
  children: React.ReactNode;
}) {
  return (
    <li className="group/fait relative flex min-h-17 items-center gap-3 border-b border-current/15 px-2.5 py-2.5 last:border-b-0">
      <Icone aria-hidden="true" strokeWidth={1.9} className="size-6 shrink-0" />
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="text-caption">
          <Link
            href={href}
            className="font-medium after:absolute after:inset-0 after:rounded-md"
          >
            {rubrique}
          </Link>
          {precision ? ` · ${precision}` : null}
        </span>
        <span className="text-headline font-semibold tabular">{children}</span>
      </div>
      <ChevronRight
        aria-hidden="true"
        className="size-5 shrink-0 transition-transform duration-200 ease-out group-hover/fait:translate-x-0.5"
      />
    </li>
  );
}

function CahierEnfant({ enfant }: { enfant: Enfant }) {
  const id = React.useId();
  const { student, latest_report_card: bulletin, balances } = enfant;
  const [nom, prenom] = couperNom(student);
  const dus = (balances ?? []).filter((solde) => solde.balance_minor > 0);
  return (
    <Cahier
      nom={student.display_name}
      aria-labelledby={id}
      etiquette={
        <div className="flex items-center gap-4">
          <Initiales nom={student.display_name} taille="lg" />
          <div className="flex min-w-0 flex-1 flex-col">
            <h2 id={id} className="pr-12">
              <Link
                href={lienEnfant(student.id)}
                className="block after:absolute after:inset-0 after:rounded-lg"
              >
                {nom ? (
                  <span className="block text-small font-medium text-texte-2">
                    {nom}
                  </span>
                ) : null}{" "}
                <span className="block text-heading font-semibold break-words">
                  {prenom}
                </span>
              </Link>
            </h2>
            <p className="text-small text-texte-2">
              {enfant.class?.display_name ?? "Sans classe"}
              {enfant.year ? (
                <>
                  {" · "}
                  <span className="whitespace-nowrap">{enfant.year.name}</span>
                </>
              ) : null}
            </p>
          </div>
          <span
            aria-hidden="true"
            className="absolute top-4 right-4 inline-flex size-10 items-center justify-center rounded-full bg-survol text-texte-1 transition-transform duration-200 ease-out group-hover/etiquette:rotate-45"
          >
            <ArrowUpRight strokeWidth={1.9} className="size-5" />
          </span>
        </div>
      }
    >
      <ul className="flex flex-1 flex-col px-2 pt-1">
        <Fait
          icone={Award}
          rubrique="Bulletins"
          href={lienEnfant(student.id, "bulletins")}
        >
          {bulletin ? (
            <span className="flex flex-wrap items-baseline gap-x-2">
              <span className="text-title">
                {formatPourcentage(bulletin.percentage)}
              </span>
              <span className="text-small font-medium">
                {[
                  titreBulletin(bulletin),
                  formatRang(bulletin.rank, bulletin.class_size),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            </span>
          ) : (
            "Aucun bulletin publié"
          )}
        </Fait>
        <Fait
          icone={CalendarCheck}
          rubrique="Absences et retards"
          precision="30 derniers jours"
          href={lienEnfant(student.id, "absences")}
        >
          {resumeAbsences(enfant.alerts)}
        </Fait>
        {balances ? (
          <Fait
            icone={Wallet}
            rubrique="Paiements"
            href={lienEnfant(student.id, "paiements")}
          >
            {dus.length > 0
              ? `${dus
                  .map((solde) => formatMontant(solde.balance_minor, solde.currency))
                  .join(" et ")} à payer`
              : "Rien à payer"}
          </Fait>
        ) : null}
      </ul>
      <ul className="flex flex-wrap gap-2 px-2 pt-1.5 pb-2.5">
        {(
          [
            ["notes", "Notes"],
            ["horaires", "Emploi du temps"],
            ["documents", "Documents"],
          ] as const
        ).map(([onglet, libelle]) => (
          <li key={onglet} className="flex-auto">
            <Link
              href={lienEnfant(student.id, onglet)}
              className="flex min-h-11 items-center justify-center rounded-full bg-fond px-3.5 text-small font-semibold text-texte-1 transition-transform duration-150 ease-out hover:-translate-y-0.5 active:translate-y-0"
            >
              {libelle}
            </Link>
          </li>
        ))}
      </ul>
    </Cahier>
  );
}

export function AccueilFamille() {
  const { tenant, profiles, current_year } = useSession();
  const enfants = useEnfants();
  const eleveSeul = profiles.student_id !== null && profiles.guardian_id === null;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre={eleveSeul ? "Mon dossier" : "Mes enfants"}
        precision={current_year?.name}
        contexte={tenant.name}
      />
      <EtatLecture
        lecture={enfants}
        titreErreur="Les dossiers n'ont pas pu être chargés."
        chargement={
          <SqueletteAplats className="h-96" libelle="Chargement des dossiers…" />
        }
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucun enfant n'est encore rattaché à votre compte."
            description="L'école doit d'abord vérifier votre lien avec l'élève. Adressez-vous au secrétariat, puis actualisez cette page."
            action={
              <Button
                variant="secondary"
                loading={enfants.isFetching}
                loadingText="Actualisation…"
                onClick={() => void enfants.refetch()}
              >
                Actualiser
              </Button>
            }
          />
        }
      >
        {({ items }) => {
          const actions = actionsAttendues(items);
          return (
            <>
              <SectionPage titre="À traiter" className="not-first:mt-0">
                {actions.length > 0 ? (
                  <ul className="grid gap-2 md:grid-cols-2 md:gap-3">
                    {actions.map(({ cle, ...action }) => (
                      <LigneAction key={cle} {...action} />
                    ))}
                  </ul>
                ) : (
                  <p className="flex items-center gap-2.5 text-body text-texte-2">
                    <CircleCheck
                      aria-hidden="true"
                      strokeWidth={1.9}
                      className="size-5.5 shrink-0 text-succes"
                    />
                    <span>Rien ne demande votre attention.</span>
                  </p>
                )}
              </SectionPage>
              <div
                className={cn(
                  "grid gap-4",
                  items.length > 1
                    ? "md:grid-cols-[repeat(auto-fit,minmax(20rem,1fr))]"
                    : "max-w-texte",
                )}
              >
                {items.map((enfant) => (
                  <CahierEnfant key={enfant.student.id} enfant={enfant} />
                ))}
              </div>
            </>
          );
        }}
      </EtatLecture>
    </CorpsPage>
  );
}
