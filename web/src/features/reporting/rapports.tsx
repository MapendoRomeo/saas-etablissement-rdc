"use client";

/** Rapports de l'établissement : choix, filtres, tableaux et export. */

import * as React from "react";
import Link from "next/link";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { Info } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { PastilleGlissante } from "@/components/patterns/pastille-glissante";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import {
  FichiersPrepares,
  MenuExport,
  RefusExport,
  type ExportRefuse,
} from "@/features/reporting/export-rapport";
import {
  FiltresRapport,
  clesDe,
} from "@/features/reporting/filtres-rapport";
import { ChiffresRapport } from "@/features/reporting/chiffres-rapport";
import { Definitions } from "@/features/reporting/graphique-rapport";
import { TableauRapport } from "@/features/reporting/tableau-rapport";
import type { CodeRapport, Rapport } from "@/features/reporting/types";
import { useLecture } from "@/lib/api/requetes";
import { formatTime } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

/** Mêmes permissions que l'API : toutes sont nécessaires. */
const RAPPORTS: readonly {
  code: CodeRapport;
  libelle: string;
  permissions: readonly string[];
}[] = [
  {
    code: "enrollments",
    libelle: "Effectifs",
    permissions: ["enrollment.read"],
  },
  { code: "attendance", libelle: "Assiduité", permissions: ["attendance.read"] },
  { code: "results", libelle: "Résultats", permissions: ["grade.read"] },
  {
    code: "finance",
    libelle: "Finances",
    permissions: ["invoice.read", "payment.read"],
  },
  { code: "staff", libelle: "Personnel", permissions: ["employee.read"] },
  {
    code: "payroll",
    libelle: "Paie",
    permissions: ["payroll.read", "salary.read"],
  },
];

const nomDe = (rapport: CodeRapport) =>
  RAPPORTS.find(({ code }) => code === rapport)?.libelle ?? rapport;

function useUrl() {
  const router = useRouter();
  const chemin = usePathname();
  const recherche = useSearchParams();
  const modifier = React.useCallback(
    (changements: Record<string, string | null>) => {
      const suivant = new URLSearchParams(window.location.search);
      for (const [cle, valeur] of Object.entries(changements)) {
        if (valeur) suivant.set(cle, valeur);
        else suivant.delete(cle);
      }
      const texte = suivant.toString();
      router.replace(texte ? `${chemin}?${texte}` : chemin, { scroll: false });
    },
    [router, chemin],
  );
  return { lire: (cle: string) => recherche.get(cle) ?? "", modifier };
}

/** Chaque rapport a son adresse : un lien l'ouvre, sans les filtres d'un autre. */
function ChoixRapport({
  disponibles,
  courant,
  annee,
}: {
  disponibles: readonly { code: CodeRapport; libelle: string }[];
  courant: CodeRapport;
  annee: string;
}) {
  return (
    <nav
      aria-label="Rapports disponibles"
      className="relative -mx-1 flex max-w-full gap-1 self-start overflow-x-auto rounded-full bg-structure p-1 [scrollbar-width:none]"
    >
      <PastilleGlissante
        selecteur='[aria-current="page"]'
        cle={courant}
        className="bg-encre"
      />
      {disponibles.map(({ code, libelle }) => (
        <Link
          key={code}
          href={`/rapports?rapport=${code}${annee ? `&annee=${annee}` : ""}`}
          aria-current={code === courant ? "page" : undefined}
          className={cn(
            "relative inline-flex min-h-11 shrink-0 items-center rounded-full px-4 text-small font-semibold transition-colors duration-200 focus-visible:-outline-offset-3 md:min-h-9 pointer-coarse:min-h-11",
            code === courant
              ? "text-sur-encre focus-visible:outline-sur-encre"
              : "text-texte-2 hover:text-texte-1",
          )}
        >
          {libelle}
        </Link>
      ))}
    </nav>
  );
}

function CorpsRapport({
  rapport,
  surPage,
}: {
  rapport: Rapport;
  surPage: (parametre: string, page: number) => void;
}) {
  const avis = rapport.notices.map((texte) => (
    <p key={texte} className="flex items-start gap-2 text-small text-texte-2">
      <Info
        aria-hidden="true"
        strokeWidth={1.75}
        className="mt-0.5 size-4 shrink-0"
      />
      {texte}
    </p>
  ));
  if (rapport.tables.every(({ rows }) => rows.length === 0)) {
    return (
      <EmptyState
        title="Aucune donnée pour ce rapport."
        description={
          rapport.notices[0] ??
          "Élargissez l'intervalle de dates ou retirez un filtre."
        }
      />
    );
  }
  return (
    <div className="flex flex-col gap-10">
      <ChiffresRapport rapport={rapport} />
      {avis.length > 0 ? (
        <div className="flex flex-col gap-1.5">{avis}</div>
      ) : null}
      {rapport.tables.map((tableau) => (
        <TableauRapport
          key={tableau.code}
          tableau={tableau}
          surPage={surPage}
        />
      ))}
      <Definitions titre="Définitions" elements={rapport.definitions} />
    </div>
  );
}

export function EcranRapports() {
  const { peut, peutTout } = usePermissions();
  const { annee, estCourante } = useAnnee();
  const { lire, modifier } = useUrl();
  const [refus, setRefus] = React.useState<ExportRefuse | null>(null);
  const disponibles = peut("report.read")
    ? RAPPORTS.filter(({ permissions }) => peutTout(permissions))
    : [];
  const courant = (
    disponibles.find(({ code }) => code === lire("rapport")) ?? disponibles[0]
  )?.code;

  const parametres = {
    year_id: estCourante ? undefined : annee?.id,
    ...(courant
      ? Object.fromEntries(clesDe(courant).map((cle) => [cle, lire(cle)]))
      : {}),
  };
  const lecture = useLecture<Rapport>(courant ? `/reports/${courant}` : null, {
    // Les pages ne valent qu'à l'écran : l'export reprend `parametres`, sans elles.
    parametres: {
      ...parametres,
      page: lire("page"),
      expiring_page: lire("expiring_page"),
    },
    garderPrecedent: true,
  });
  // Pendant un changement de rapport, `data` est encore l'ancien.
  const rapport =
    lecture.data?.report === courant ? lecture.data : undefined;

  if (!courant) {
    return (
      <CorpsPage>
        <EntetePage titre="Rapports" />
        <EmptyState
          title="Aucun rapport ne vous est ouvert."
          description="Votre rôle ne donne accès aux données d'aucun rapport. Contactez la direction."
        />
      </CorpsPage>
    );
  }
  return (
    <CorpsPage>
      <EntetePage
        titre="Rapports"
        contexte={
          rapport
            ? [
                `Année ${rapport.year.name}`,
                ...rapport.filters,
                lecture.isFetching
                  ? "Mise à jour…"
                  : `Calculé à ${formatTime(rapport.generated_at)}`,
              ]
            : undefined
        }
        actions={
          rapport ? (
            <MenuExport
              rapport={rapport}
              parametres={parametres}
              surRefus={setRefus}
            />
          ) : undefined
        }
      />
      <ChoixRapport
        disponibles={disponibles}
        courant={courant}
        annee={lire("annee")}
      />
      <FiltresRapport
        code={courant}
        options={rapport?.options}
        lire={lire}
        modifier={(changements) => {
          setRefus(null);
          modifier({ page: null, expiring_page: null, ...changements });
        }}
      />
      {refus && refus.demande.report === courant ? (
        <RefusExport refus={refus} surPrepare={() => setRefus(null)} />
      ) : null}
      <FichiersPrepares nomDe={nomDe} />
      {lecture.error?.code === "NO_ACTIVE_YEAR" ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Les rapports portent sur une année. La direction doit en activer une."
        />
      ) : (
        <EtatLecture
          lecture={{ ...lecture, data: rapport }}
          titreErreur="Le rapport n'a pas pu être calculé."
          chargement={
            <SkeletonTable rows={8} columns={6} label="Calcul du rapport…" />
          }
        >
          {(donnees) => (
            <CorpsRapport
              rapport={donnees}
              surPage={(parametre, page) =>
                modifier({ [parametre]: page > 1 ? String(page) : null })
              }
            />
          )}
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
