"use client";

import Link from "next/link";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { StatutEcole } from "@/features/roles/statut-ecole";
import { SectionCampus } from "@/features/tenant/campus";
import { MONNAIES } from "@/features/tenant/libelles";
import { SectionNumerotations } from "@/features/tenant/numerotations";
import type { Ecole } from "@/features/tenant/types";
import { useLecture } from "@/lib/api/requetes";
import { SiPermission, usePermissions } from "@/lib/session";

/** Identité, campus et numérotations de l'établissement (UX-SET-04). */
export function EcranEtablissement() {
  const lecture = useLecture<Ecole>("/school");
  const ecole = lecture.data;
  const { peut, souscrit } = usePermissions();
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Établissement"
        contexte={ecole ? [ecole.name, ecole.school_code] : undefined}
        actions={
          ecole ? (
            <SiPermission code="tenant.settings.update">
              <Button asChild>
                <Link href="/configuration/etablissement/identite">
                  {ecole.id ? "Modifier l'identité" : "Renseigner l'identité"}
                </Link>
              </Button>
            </SiPermission>
          ) : null
        }
      />
      <SectionPage
        titre="Identité"
        aide="Reprise en tête des bulletins, des factures et des reçus."
      >
        <EtatLecture
          lecture={lecture}
          titreErreur="L'identité n'a pas pu être chargée."
          chargement={
            <SkeletonTable rows={8} columns={2} label="Chargement de l'identité…" />
          }
        >
          {(valeurs) => (
            <ListeDefinitions
              elements={[
                { libelle: "Nom", valeur: valeurs.name },
                { libelle: "Dénomination officielle", valeur: valeurs.legal_name },
                { libelle: "Devise de l'école", valeur: valeurs.motto },
                { libelle: "Code de l'école", valeur: valeurs.school_code },
                { libelle: "Numéro d'agrément", valeur: valeurs.approval_number },
                {
                  libelle: "Province éducationnelle",
                  valeur: valeurs.education_province,
                },
                { libelle: "Sous-division", valeur: valeurs.district },
                { libelle: "Commune", valeur: valeurs.commune },
                { libelle: "Adresse", valeur: valeurs.address },
                { libelle: "Téléphone", valeur: valeurs.phone },
                { libelle: "E-mail", valeur: valeurs.email },
                {
                  libelle: "Monnaie de référence",
                  valeur: MONNAIES[valeurs.base_currency],
                },
                ...(souscrit("finance")
                  ? [
                      {
                        libelle: "Taux de change",
                        valeur: (
                          <span className="flex flex-wrap gap-x-2">
                            Saisi, puis validé par l&apos;école
                            {peut("exchange_rate.manage") ? (
                              <Link
                                href="/finances/taux"
                                className="text-action underline-offset-4 hover:underline"
                              >
                                Voir les taux
                              </Link>
                            ) : null}
                          </span>
                        ),
                      },
                    ]
                  : []),
              ]}
            />
          )}
        </EtatLecture>
      </SectionPage>
      <StatutEcole />
      <SectionCampus />
      <SectionNumerotations />
    </CorpsPage>
  );
}
