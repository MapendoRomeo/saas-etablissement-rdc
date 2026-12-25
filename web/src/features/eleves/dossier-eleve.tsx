"use client";

import Link from "next/link";
import {
  ListeDefinitions,
  SectionPage,
  type ElementDefinition,
} from "@/components/patterns/page";
import { EtatCompte } from "@/features/eleves/etat-compte";
import {
  LIBELLES_GENRE,
  age,
  formatTelephone,
} from "@/features/eleves/libelles";
import {
  SectionFraisApplicables,
  SectionInscriptions,
} from "@/features/eleves/section-inscriptions";
import { SectionTuteurs } from "@/features/eleves/section-tuteurs";
import type { Eleve } from "@/features/eleves/types";
import { formatDate, formatLongDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** Identité et parcours à gauche, tuteurs en colonne d'appoint. */
export function DossierEleve({ eleve }: { eleve: Eleve }) {
  return (
    <div className="grid gap-x-14 gap-y-10 xl:grid-cols-[minmax(0,1fr)_360px]">
      <div className="flex min-w-0 flex-col gap-10">
        <SectionIdentite eleve={eleve} />
        <SectionInscriptions eleve={eleve} />
        <SectionFraisApplicables eleve={eleve} />
      </div>
      {/* Au téléphone, joindre la famille passe avant l'état civil. */}
      <div className="min-w-0 max-xl:order-first">
        <SectionTuteurs eleve={eleve} />
      </div>
    </div>
  );
}

/** Ce qui est connu, puis en une phrase ce qui manque : pas de ligne vide. */
function SectionIdentite({ eleve }: { eleve: Eleve }) {
  const { peut } = usePermissions();
  const elements: ElementDefinition[] = [
    {
      libelle: "Naissance",
      valeur: eleve.birth_date
        ? [
            `${formatLongDate(eleve.birth_date)} (${age(eleve.birth_date)} ans)`,
            eleve.birth_place,
          ]
            .filter(Boolean)
            .join(", ")
        : null,
    },
    {
      libelle: "Sexe",
      valeur: eleve.gender ? LIBELLES_GENRE[eleve.gender] : null,
    },
    { libelle: "Nationalité", valeur: eleve.nationality },
    { libelle: "Adresse", valeur: eleve.address },
    {
      libelle: "Téléphone",
      valeur: eleve.phone ? formatTelephone(eleve.phone) : null,
    },
    { libelle: "E-mail", valeur: eleve.email },
    { libelle: "Numéro permanent", valeur: eleve.permit_number },
    { libelle: "Catégorie", valeur: eleve.category?.name },
    { libelle: "Admis le", valeur: formatDate(eleve.admission_date) },
  ];
  const manquants = elements
    .filter(({ valeur }) => !valeur)
    .map(({ libelle }) => libelle.toLowerCase());
  return (
    <SectionPage titre="Identité">
      <ListeDefinitions
        elements={[
          ...elements.filter(({ valeur }) => valeur),
          ...(eleve.account
            ? [
                {
                  libelle: "Compte de l'élève",
                  valeur: (
                    <span className="flex flex-wrap gap-x-2">
                      <EtatCompte compte={eleve.account} />
                      {eleve.account.email}
                    </span>
                  ),
                },
              ]
            : []),
          ...(eleve.notes
            ? [{ libelle: "Observations internes", valeur: eleve.notes }]
            : []),
        ]}
      />
      {manquants.length > 0 ? (
        <p className="text-small text-texte-2">
          Non renseigné : {manquants.join(", ")}.{" "}
          {peut("student.update") && eleve.status !== "archived" ? (
            <Link
              href={`/eleves/${eleve.id}/modifier`}
              className="font-semibold text-action underline-offset-4 hover:underline"
            >
              Compléter
            </Link>
          ) : null}
        </p>
      ) : null}
    </SectionPage>
  );
}
