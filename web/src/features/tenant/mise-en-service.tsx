"use client";

import Link from "next/link";
import { ArrowRight, ArrowUpRight, Check } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonCards } from "@/components/patterns/skeleton-cards";
import { Button } from "@/components/ui/button";
import {
  actionEtape,
  etapeOuvrable,
  etapesATraiter,
  etapesBloquantes,
  precisionEtape,
  useMiseEnService,
} from "@/features/tenant/etapes-configuration";
import type { EtapeConfiguration, MiseEnService } from "@/features/tenant/types";
import { accesAutorise, pageExiste, refusAcces } from "@/lib/navigation/plan";
import { useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

/** Assistant de mise en service (UX-TNT-01) : l'état vient des données. */
export function EcranMiseEnService() {
  const lecture = useMiseEnService();
  const donnees = lecture.data;
  const terminees = donnees?.steps.filter((etape) => etape.done).length ?? 0;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Mise en service"
        precision={
          donnees
            ? `${terminees} ${terminees > 1 ? "étapes terminées" : "étape terminée"} sur ${donnees.steps.length}`
            : undefined
        }
        contexte={donnees?.year ? `Année ${donnees.year.name}` : undefined}
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="L'avancement n'a pas pu être calculé."
        chargement={
          <SkeletonCards count={12} label="Chargement des étapes…" />
        }
      >
        {(etat) => <Parcours etat={etat} terminees={terminees} />}
      </EtatLecture>
    </CorpsPage>
  );
}

function Parcours({
  etat,
  terminees,
}: {
  etat: MiseEnService;
  terminees: number;
}) {
  const session = useSession();
  const { steps } = etat;
  const suivante = etapesATraiter(steps, session)[0];
  const inscriptions =
    pageExiste("/eleves") && accesAutorise("/eleves", session);
  return (
    <div className="flex flex-col gap-6">
      {etat.completed ? (
        <Alerte
          ton="succes"
          titre="L'école est configurée."
          action={
            inscriptions ? (
              <Button asChild variant="secondary">
                <Link href="/eleves">Inscrire les élèves</Link>
              </Button>
            ) : undefined
          }
        >
          Chaque réglage reste modifiable depuis cette page.
        </Alerte>
      ) : (
        <div
          role="progressbar"
          aria-label="Avancement de la configuration"
          aria-valuemin={0}
          aria-valuemax={steps.length}
          aria-valuenow={terminees}
          className="flex h-3 gap-1 text-action"
        >
          {steps.map((etape) => (
            <span
              key={etape.code}
              className={cn(
                "flex-1 rounded-full",
                etape.done
                  ? "origin-left animate-avance bg-current"
                  : "hachure opacity-45",
              )}
            />
          ))}
        </div>
      )}
      <ol
        aria-label="Étapes de la configuration"
        className="grid gap-3 md:grid-cols-2 lg:grid-cols-3"
      >
        {steps.map((etape, rang) => (
          <CaseEtape
            key={etape.code}
            etape={etape}
            rang={rang + 1}
            etapes={steps}
            suivante={etape === suivante}
          />
        ))}
      </ol>
    </div>
  );
}

/**
 * Une étape : pleine quand elle est faite, hachurée quand il reste à faire, à
 * l'encre quand c'est la prochaine.
 */
function CaseEtape({
  etape,
  rang,
  etapes,
  suivante,
}: {
  etape: EtapeConfiguration;
  rang: number;
  etapes: readonly EtapeConfiguration[];
  suivante: boolean;
}) {
  const session = useSession();
  const bloquee = !etape.done && etapesBloquantes(etape, etapes).length > 0;
  const ouvrable = !bloquee && etapeOuvrable(etape, session);
  return (
    <li
      className={cn(
        "group/etape relative isolate flex flex-col gap-2 overflow-hidden rounded-xl p-5 md:min-h-44 md:gap-4",
        // Au téléphone, la prochaine étape ne se cherche pas sous les autres.
        suivante && "max-md:order-first",
        etape.done
          ? "bg-sarcelle text-encre-sarcelle"
          : suivante
            ? "bg-encre text-sur-encre"
            : "bg-structure text-texte-1",
        etape.done &&
          ouvrable &&
          "transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0",
      )}
    >
      {etape.done || suivante ? null : (
        <span
          aria-hidden="true"
          className="hachure absolute inset-0 -z-1 text-texte-3 opacity-15"
        />
      )}
      <div className="flex items-start justify-between gap-3">
        <span
          aria-hidden="true"
          className="text-display font-semibold tabular"
        >
          {rang}
        </span>
        {etape.done ? (
          <span
            aria-hidden="true"
            className="inline-flex size-9 items-center justify-center rounded-full bg-encre-sarcelle text-sarcelle"
          >
            <Check strokeWidth={2.4} className="size-4.5" />
          </span>
        ) : suivante ? (
          <span className="rounded-full bg-sur-encre/15 px-3 py-1 text-caption font-medium">
            Prochaine étape
          </span>
        ) : null}
      </div>
      <div className="mt-auto flex items-end justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <h2 className="text-headline font-semibold">
            {etape.label}
            <span className="sr-only">
              {etape.done ? " : terminée" : " : à faire"}
            </span>
          </h2>
          <p className="text-small">{precisionEtape(etape, etapes)}</p>
          {!bloquee && !ouvrable && pageExiste(etape.href) ? (
            <p className="text-caption">
              {refusAcces(etape.href, session) === "module"
                ? "Non compris dans l'abonnement"
                : "Réservé à un autre rôle"}
            </p>
          ) : null}
        </div>
        {etape.done && ouvrable ? (
          <Link
            href={etape.href}
            aria-label={`${actionEtape(etape)} : ${etape.label}`}
            className="-mr-1 -mb-1 inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 after:absolute after:inset-0 after:rounded-xl"
          >
            <ArrowUpRight
              aria-hidden="true"
              strokeWidth={1.9}
              className="size-4.5 transition-transform duration-200 ease-out group-hover/etape:rotate-45"
            />
          </Link>
        ) : null}
      </div>
      {!etape.done && ouvrable ? (
        <Button
          asChild
          variant={suivante ? "primary" : "secondary"}
          className={cn(
            "self-start",
            suivante &&
              "bg-fond text-texte-1 hover:bg-survol focus-visible:outline-sur-encre",
          )}
        >
          <Link href={etape.href}>
            {actionEtape(etape)}
            <ArrowRight aria-hidden="true" className="size-4" />
          </Link>
        </Button>
      ) : null}
    </li>
  );
}
