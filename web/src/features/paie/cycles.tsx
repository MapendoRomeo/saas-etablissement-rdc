"use client";

/** Cycles de paie et leur état (UX-HR-04), avec la création d'un cycle. */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { ArrowUpRight, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  choixRequis,
  dateOptionnelle,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  AvisMontantsMasques,
  MontantPaie,
  STATUTS_CYCLE,
  StatutDuCycle,
  salaires,
} from "@/features/paie/affichage";
import {
  EmployesAEcarter,
  correspondancesEcartes,
  exclusionsSaisies,
  exigerMotifsEcartes,
  reglesEcartes,
} from "@/features/paie/ecartes";
import { ParcoursCycle } from "@/features/paie/parcours";
import {
  AIDE_JOURS_DE_TRAVAIL,
  lireJours,
  phraseReprise,
  useReprise,
} from "@/features/paie/reprise";
import { MontantsCycle, libelleNet } from "@/features/paie/resume-cycle";
import type {
  Cycle,
  CycleDetail,
  PageDeCycles,
  StatutCycle,
} from "@/features/paie/types";
import { useEcriture } from "@/lib/api/requetes";
import { aujourdhui, formatDate } from "@/lib/format";
import { SiPermission } from "@/lib/session";

/** Mois proposés : le suivant, le courant et les onze précédents. */
export function moisProposes(jour: string): { valeur: string; libelle: string }[] {
  const [annee, mois] = jour.split("-").map(Number) as [number, number];
  return Array.from({ length: 13 }, (_, rang) => {
    const date = new Date(Date.UTC(annee, mois - rang, 1));
    const libelle = new Intl.DateTimeFormat("fr-FR", {
      month: "long",
      year: "numeric",
      timeZone: "UTC",
    }).format(date);
    return {
      valeur: date.toISOString().slice(0, 7),
      libelle: libelle.charAt(0).toUpperCase() + libelle.slice(1),
    };
  });
}

/** « 2026-02 » → premier et dernier jour du mois. */
export function bornesDuMois(mois: string): {
  period_start: string;
  period_end: string;
} {
  const [annee, numero] = mois.split("-").map(Number) as [number, number];
  return {
    period_start: `${mois}-01`,
    period_end: new Date(Date.UTC(annee, numero, 0)).toISOString().slice(0, 10),
  };
}

const schemaCycle = z
  .object({
    period_start: choixRequis("Choisissez le mois à payer."),
    payment_date: dateOptionnelle(),
    working_days: z.string(),
    avec_ecartes: z.boolean(),
    ecartes: reglesEcartes,
  })
  .superRefine(({ avec_ecartes, ecartes }, contexte) => {
    if (avec_ecartes) exigerMotifsEcartes(contexte, ecartes);
  });

function FormulaireCycle({ surAnnulation }: { surAnnulation: () => void }) {
  const router = useRouter();
  const [mois] = React.useState(() => moisProposes(aujourdhui()));
  const formulaire = useFormulaire({
    schema: schemaCycle,
    valeurs: {
      period_start: mois[1]?.valeur ?? "",
      payment_date: "",
      working_days: "",
      avec_ecartes: false,
      ecartes: {},
    },
  });
  const [periode, avecEcartes] = formulaire.watch([
    "period_start",
    "avec_ecartes",
  ]);
  const { ecartes = {} } = formulaire.watch();
  const reprise = useReprise(periode || null).data?.summary;
  const phrase = reprise ? phraseReprise(reprise) : null;
  const absences = reprise !== undefined && reprise.absences > 0;
  const creer = useEcriture<z.output<typeof schemaCycle>, CycleDetail>({
    chemin: "/payroll/runs",
    corps: (saisie) => ({
      ...bornesDuMois(saisie.period_start),
      payment_date: saisie.payment_date,
      working_days: absences ? lireJours(saisie.working_days) : null,
      exclusions: saisie.avec_ecartes ? exclusionsSaisies(saisie.ecartes) : [],
    }),
    invalide: ["/payroll/runs"],
    apresSucces: (cycle) => router.push(`/personnel/paie/${cycle.id}`),
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        // Exigés seulement si une absence est saisie pour le mois choisi.
        if (absences && lireJours(saisie.working_days) === null) {
          formulaire.setError("working_days", {
            message: "Indiquez un nombre de jours, de 1 à 31.",
          });
          return;
        }
        await creer.mutateAsync(saisie);
      }}
      correspondances={{
        period_end: "period_start",
        ...correspondancesEcartes(ecartes),
      }}
    >
      <ChampChoix
        nom="period_start"
        libelle="Mois à payer"
        aide="Un cycle couvre un mois civil entier. Une arrivée ou un départ en cours de mois est calculé au jour près."
        options={mois}
      />
      {phrase ? (
        <p role="status" className="text-small font-medium">
          {phrase}.
        </p>
      ) : null}
      {absences ? (
        <ChampTexte
          nom="working_days"
          libelle="Jours de travail du mois"
          aide={AIDE_JOURS_DE_TRAVAIL}
          inputMode="decimal"
          maxLength={5}
        />
      ) : null}
      <ChampDate nom="payment_date" libelle="Versement prévu le" facultatif />
      <ChampInterrupteur
        nom="avec_ecartes"
        libelle="Ne pas payer tout le personnel"
        aide="Sinon, toutes les personnes sous contrat ce mois-là sont payées."
      />
      {avecEcartes && periode ? <EmployesAEcarter mois={periode} /> : null}
      <p className="text-small text-texte-2">
        Trois personnes différentes interviennent : vous préparez ce cycle, une
        deuxième l&apos;approuve, une troisième le verse. Si votre école
        n&apos;a pas trois personnes habilitées, vous pourrez le verser
        vous-même avec un motif, signalé à son propriétaire ; jamais
        l&apos;approuver.
      </p>
      <ActionsFormulaire
        libelle="Préparer le cycle"
        libelleEnCours="Préparation…"
        surAnnulation={surAnnulation}
      />
    </Formulaire>
  );
}

/** Le cycle le plus récent : son net, où il en est, et le chemin pour l'ouvrir. */
function DernierCycle({ cycle }: { cycle: Cycle }) {
  return (
    <section
      aria-label="Dernier cycle"
      className="group/cycle relative flex flex-col gap-7 rounded-xl bg-rose p-5 text-encre-rose transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0 md:p-8"
    >
      <div className="flex items-start justify-between gap-6">
        <h2 className="text-title font-semibold">
          <Link
            href={`/personnel/paie/${cycle.id}`}
            className="after:absolute after:inset-0 after:rounded-xl"
          >
            {cycle.period_label}
          </Link>{" "}
          <span className="font-normal">
            {STATUTS_CYCLE[cycle.status].libelle.toLowerCase()}
          </span>
        </h2>
        <span
          aria-hidden="true"
          className="inline-flex size-11 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 transition-transform duration-200 ease-out group-hover/cycle:rotate-45"
        >
          <ArrowUpRight strokeWidth={1.9} className="size-5" />
        </span>
      </div>
      <div className="flex flex-col gap-1">
        {cycle.status === "draft" ? null : (
          <p className="text-small font-semibold">{libelleNet(cycle)}</p>
        )}
        <MontantsCycle cycle={cycle} />
      </div>
      {cycle.status === "cancelled" ? null : (
        <ParcoursCycle cycle={cycle} resume />
      )}
    </section>
  );
}

/** Visible tant qu'un salaire reste dû, quels que soient la page et le filtre. */
function SalairesDus({ cycles }: { cycles: PageDeCycles["unpaid_runs"] }) {
  if (cycles.length === 0) return null;
  const nombre = cycles.reduce((n, c) => n + c.employee_count, 0);
  return (
    <Alerte
      ton="attention"
      titre={`${salaires(nombre)} à verser de nouveau`}
    >
      Un virement n&apos;a pas abouti :{" "}
      {cycles.map(({ id, period_label, employee_count }, rang) => (
        <React.Fragment key={id}>
          {rang > 0 ? ", " : null}
          <Link
            href={`/personnel/paie/${id}`}
            className="font-medium text-action underline"
          >
            {period_label}
          </Link>{" "}
          ({employee_count})
        </React.Fragment>
      ))}
      .
    </Alerte>
  );
}

export function EcranCycles() {
  const [ouvert, setOuvert] = React.useState(false);
  const liste = useListe<Cycle>("/payroll/runs", { filtres: ["status"] });
  const preparer = (variante: "primary" | "secondary") => (
    <SiPermission code="payroll.create">
      <Button variant={variante} onClick={() => setOuvert(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Préparer un cycle
      </Button>
    </SiPermission>
  );
  const masques = liste.lecture.data?.items.some(
    (c) => !c.totals_visible && c.total_net_base_minor === null,
  );
  const page = liste.lecture.data as PageDeCycles | undefined;
  // Trier par un net masqué n'aurait aucun effet : l'API garde alors l'ordre des mois.
  const totauxLisibles = page?.items.some((c) => c.totals_visible) ?? false;
  const dernier =
    liste.page === 1 && !liste.filtree
      ? page?.items.find(({ reverses_run_id }) => !reverses_run_id)
      : null;
  return (
    <CorpsPage>
      <EntetePage
        titre="Paie"
        actions={
          // Sur un petit téléphone, le second bouton passe à la ligne.
          <div className="flex max-w-[calc(100vw-2rem)] flex-wrap items-center gap-2">
            <Button asChild variant="secondary">
              <Link href="/personnel/paie/rubriques">Éléments de paie</Link>
            </Button>
            {preparer("primary")}
          </div>
        }
      />
      <SalairesDus cycles={page?.unpaid_runs ?? []} />
      {dernier ? <DernierCycle cycle={dernier} /> : null}
      {masques ? <AvisMontantsMasques /> : null}
      <SectionPage titre={dernier ? "Tous les cycles" : undefined}>
        <TableauListe
          liste={liste}
          legende="Cycles de paie"
          entite={{ singulier: "cycle", pluriel: "cycles" }}
          filtres={[
            {
              cle: "status",
              libelle: "Statut",
              options: (Object.keys(STATUTS_CYCLE) as StatutCycle[]).map(
                (statut) => ({
                  valeur: statut,
                  libelle: STATUTS_CYCLE[statut].libelle,
                }),
              ),
            },
          ]}
          cle={(cycle) => cycle.id}
          href={(cycle) => `/personnel/paie/${cycle.id}`}
          colonnes={[
            {
              cle: "period",
              titre: "Période",
              triable: true,
              rendu: (c) => c.period_label,
            },
            {
              cle: "status",
              titre: "Statut",
              mobile: "valeur",
              rendu: (c) => <StatutDuCycle statut={c.status} />,
            },
            {
              cle: "employees",
              titre: "Employés",
              alignement: "droite",
              rendu: (c) =>
                c.status === "draft" ? (
                  <span className="text-texte-3">à calculer</span>
                ) : (
                  <>
                    {c.employee_count}
                    {/* Au téléphone, la colonne n'a plus de titre. */}
                    <span className="md:hidden">
                      {c.employee_count > 1 ? " employés" : " employé"}
                    </span>
                  </>
                ),
            },
            {
              cle: "net",
              titre: "Net à verser",
              triable: totauxLisibles,
              alignement: "droite",
              mobile: "valeur",
              rendu: (c) =>
                c.status === "draft" ? null : (
                  <MontantPaie
                    valeur={c.total_net_base_minor}
                    devise={c.base_currency}
                  />
                ),
            },
            {
              cle: "created_by",
              titre: "Préparé par",
              secondaire: true,
              mobile: "masquee",
              rendu: (c) => c.created_by.label,
            },
            {
              cle: "paid_at",
              titre: "Versé le",
              triable: true,
              secondaire: true,
              mobile: "masquee",
              rendu: (c) => (c.paid_at ? formatDate(c.paid_at) : null),
            },
          ]}
          vide={
            <EmptyState
              title="Aucun cycle de paie n'est encore préparé."
              description="Un cycle calcule les salaires d'un mois, puis passe par une approbation et un versement."
              action={preparer("secondary")}
            />
          }
        />
      </SectionPage>
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Préparer un cycle de paie">
          <FormulaireCycle surAnnulation={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
