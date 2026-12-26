"use client";

/** Ce que partagent l'appel par classe et l'appel par cours. */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, Clock, Lock } from "lucide-react";
import { Registre } from "@/components/patterns/avancement";
import { Statut } from "@/components/patterns/status-badge";
import {
  dUnTenant,
  jourLong,
  pluriel,
  resumer,
} from "@/features/attendance/libelles";
import { lienFeuille } from "@/features/attendance/liens";
import {
  RegistreClasse,
  casesDepuisTotaux,
  type CaseRegistre,
} from "@/features/attendance/registre";
import type { Feuille, ResumeFeuille } from "@/features/attendance/types";
import { cleLecture, useEcriture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

export type TypeSeance =
  | { session_type: "daily" }
  | { session_type: "half_day"; half_day: "morning" | "afternoon" }
  | { session_type: "course"; slot_id: string };
type Ouverture = TypeSeance & { class_id: string; date: string };

/** Crée ou retrouve la feuille d'une séance, puis y mène. */
export function useOuvrirFeuille() {
  const router = useRouter();
  const client = useQueryClient();
  const [enRoute, naviguer] = React.useTransition();
  const ouvrir = useEcriture<Ouverture, Feuille>({
    chemin: "/attendance/sessions",
    apresSucces: (feuille) => {
      // La liste sera relue au retour. La réordonner pendant l'ouverture ferait
      // glisser sous le doigt le bouton d'une autre classe.
      for (const liste of ["/attendance/today", "/attendance/lessons"]) {
        void client.invalidateQueries({
          queryKey: cleLecture(liste),
          refetchType: "none",
        });
      }
      naviguer(() => router.push(lienFeuille(feuille.id)));
    },
  });
  return { ouvrir, ouverture: ouvrir.isPending || enRoute };
}

/** La journée d'un regard : une case par classe, ou par cours. */
export function BilanDuJour({
  date,
  faits,
  attendus,
  actualisation,
}: {
  date: string;
  faits: number;
  attendus: number;
  actualisation: boolean;
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-10 gap-y-4 rounded-xl bg-menthe p-5 text-encre-menthe md:p-6">
      <p
        role="status"
        className="text-title font-semibold text-balance first-letter:uppercase"
      >
        {jourLong(date)}
        {attendus > 0
          ? ` · ${dUnTenant(`${pluriel(faits, "appel validé", "appels validés")} sur ${attendus}`)}`
          : ""}
        {actualisation ? " · mise à jour…" : ""}
      </p>
      {attendus > 0 ? (
        <Registre
          fait={faits}
          total={attendus}
          libelle={`${faits} sur ${attendus}`}
          className="gap-1.5 *:size-6 *:rounded-sm"
        />
      ) : null}
    </div>
  );
}

type PropsLigne = {
  nom: string;
  /** Matière, enseignant et salle d'un cours. */
  precision?: string;
  /** Lu après le nom : plusieurs lignes d'une journée portent la même classe. */
  complement?: string;
};

/**
 * Une classe et son registre : hachuré tant qu'il reste des élèves à appeler,
 * plein ensuite. Toute la ligne ouvre la feuille quand elle existe.
 */
function LigneClasse({
  nom,
  precision,
  complement,
  detail,
  cases,
  href,
  children,
}: PropsLigne & {
  detail: React.ReactNode;
  cases: readonly CaseRegistre[];
  href?: string;
  /** À droite : le geste ou l'état. */
  children?: React.ReactNode;
}) {
  return (
    <li
      className={cn(
        "relative -mx-3 grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-3 rounded-lg px-3 py-3.5 md:grid-cols-[minmax(0,15rem)_minmax(0,1fr)_10rem] md:gap-x-8 xl:grid-cols-[minmax(0,20rem)_minmax(0,1fr)_10rem]",
        href && "transition-colors hover:bg-survol",
      )}
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-headline font-semibold break-words text-texte-1">
          {href ? (
            <Link
              href={href}
              className="after:absolute after:inset-0 after:rounded-lg"
            >
              {nom}
              {complement ? (
                <span className="sr-only">, {complement}</span>
              ) : null}
            </Link>
          ) : (
            nom
          )}
        </span>
        {precision ? (
          <span className="text-small text-texte-1">{precision}</span>
        ) : null}
        <span className="text-small text-texte-2">{detail}</span>
      </div>
      <RegistreClasse
        cases={cases}
        className="max-md:order-last max-md:col-span-2 md:max-w-xl"
      />
      <div className="flex items-center justify-end gap-2 text-small">
        {children}
      </div>
    </li>
  );
}

const SANS_TOTAL = { present: 0, late: 0, absent: 0, justified: 0 };

/** Une classe ou un cours, selon l'état de son appel. */
export function LigneAppel({
  effectif,
  feuille,
  geste,
  ...ligne
}: PropsLigne & {
  effectif: number;
  feuille: ResumeFeuille | null;
  /** « Faire l'appel », tant que la feuille n'existe pas. */
  geste?: React.ReactNode;
}) {
  const eleves = pluriel(effectif, "élève", "élèves");
  if (!feuille) {
    return (
      <LigneClasse
        {...ligne}
        detail={eleves}
        cases={casesDepuisTotaux(effectif, SANS_TOTAL)}
      >
        {geste}
      </LigneClasse>
    );
  }
  const saisis = feuille.present + feuille.late + feuille.absent;
  if (feuille.status === "open") {
    const manquants = Math.max(0, effectif - saisis);
    return (
      <LigneClasse
        {...ligne}
        detail={eleves}
        cases={casesDepuisTotaux(effectif, feuille)}
        href={lienFeuille(feuille.id)}
      >
        <Statut ton="warning" icone={Clock}>
          {manquants > 0 ? `${manquants} sans statut` : "À valider"}
        </Statut>
      </LigneClasse>
    );
  }
  return (
    <LigneClasse
      {...ligne}
      detail={resumer(feuille)}
      // L'effectif a pu changer depuis : on montre l'appel fait.
      cases={casesDepuisTotaux(saisis, feuille)}
      href={lienFeuille(feuille.id)}
    >
      {feuille.status === "locked" ? (
        <span className="inline-flex items-center gap-1.5 text-texte-2">
          <Lock aria-hidden="true" strokeWidth={1.75} className="size-4" />
          Verrouillé
        </span>
      ) : null}
      <ChevronRight aria-hidden="true" className="size-4 text-texte-3" />
    </LigneClasse>
  );
}
